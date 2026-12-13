// 构建结束后收集产物：找到本次版本的安装包 + .sig，校验签名里的版本号，复制到 release/<平台>/。
//
// 用法：
//   node scripts/ci/collect-artifacts.mjs --platform windows-x86_64 --out release/windows-x86_64
//   node scripts/ci/collect-artifacts.mjs --platform darwin-aarch64 --out release/darwin-aarch64
//
// 产物目录里会额外写一份 artifact.json，供 make-latest-json.mjs / upload-release.mjs 读取。
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs'
import { createHash } from 'node:crypto'
import path from 'node:path'
import {
  PLATFORM_ARTIFACTS,
  PLATFORM_TARGETS,
  fail,
  parseArgs,
  readSignature,
  readVersion,
  root,
} from './lib.mjs'

const args = parseArgs(process.argv.slice(2))
const platform = args.platform

if (!platform || !PLATFORM_ARTIFACTS[platform]) {
  fail(`--platform 必须是 ${Object.keys(PLATFORM_ARTIFACTS).join(' / ')} 之一`)
}

const version = args.version ?? readVersion()
const outDir = path.resolve(process.cwd(), args.out ?? `release/${platform}`)
const spec = PLATFORM_ARTIFACTS[platform]

// 原生构建产物在 target/release，交叉构建（--target）产物在 target/<triple>/release。
const targetRoot = path.join(root, 'src-tauri', 'target')
const bundleDirs = [path.join(targetRoot, spec.bundleDir)]
if (spec.tripleBundleDir) {
  bundleDirs.push(path.join(targetRoot, spec.tripleBundleDir))
}

const candidates = []
for (const dir of bundleDirs) {
  if (!existsSync(dir)) continue
  for (const name of readdirSync(dir)) {
    if (name.endsWith('.sig')) continue
    if (!spec.match(name)) continue
    const file = path.join(dir, name)
    if (!statSync(file).isFile()) continue
    const sigPath = `${file}.sig`
    candidates.push({ file, sigPath, name, mtime: statSync(file).mtimeMs })
  }
}

if (candidates.length === 0) {
  fail(
    `在以下目录没有找到 ${platform} 的安装包：\n  - ${bundleDirs.join('\n  - ')}\n` +
      '确认 createUpdaterArtifacts 已开启，并且构建命令带了正确的 --bundles。',
  )
}

// 同一目录里可能躺着历史版本的包（本地复跑时），所以按「.sig 里的 version」筛选，
// 而不是按文件名或修改时间猜。
const matched = []
for (const candidate of candidates.sort((a, b) => b.mtime - a.mtime)) {
  if (spec.signature === false) {
    matched.push({ ...candidate, signature: null })
    continue
  }
  if (existsSync(candidate.sigPath)) {
    const sig = readSignature(candidate.sigPath)
    if (sig.version !== version) continue
    if (sig.file && sig.file !== candidate.name) {
      console.warn(`⚠ ${candidate.name} 的签名文件名是 ${sig.file}，与文件名不一致（继续，但请留意）`)
    }
    matched.push({ ...candidate, signature: sig.raw })
    continue
  }
  if (spec.signature === 'optional') {
    console.warn(`⚠ ${candidate.name} 没有 .sig，按「手动安装资产」发布（不进入 updater 清单）`)
    matched.push({ ...candidate, signature: null })
    continue
  }
}

if (matched.length === 0) {
  const detail = candidates
    .map((c) => {
      if (!existsSync(c.sigPath)) return `${c.name}（缺少 .sig）`
      const sig = readSignature(c.sigPath)
      return `${c.name}（.sig 版本 ${sig.version ?? '未知'}）`
    })
    .join('\n  - ')
  fail(`没有找到版本 ${version} 的 ${platform} 安装包及签名：\n  - ${detail}`)
}
if (matched.length > 1) {
  console.warn(`⚠ 找到 ${matched.length} 个版本 ${version} 的 ${platform} 包，取最新的：${matched[0].name}`)
}

const chosen = matched[0]
mkdirSync(outDir, { recursive: true })
copyFileSync(chosen.file, path.join(outDir, chosen.name))
if (chosen.signature) copyFileSync(chosen.sigPath, path.join(outDir, `${chosen.name}.sig`))

// macOS 首次安装用的 DMG 一并带走（不参与 updater，只作为 Release 的下载资产）
const extras = collectExtras(spec, version)
for (const extra of extras) {
  copyFileSync(extra.file, path.join(outDir, extra.name))
}
if (spec.extra && extras.length === 0) {
  fail(`没有找到版本 ${version} 的 ${platform} 额外产物（DMG）。确认构建命令带了 --bundles app,dmg。`)
}

const artifact = {
  platform: PLATFORM_TARGETS[platform],
  version,
  file: chosen.name,
  signature: chosen.signature,
  // 没有签名 = 只能手动安装（例如 Tauri 没为 deb 产出 .sig）
  updater: Boolean(chosen.signature),
  size: statSync(chosen.file).size,
  sha256: sha256(chosen.file),
  extra: extras.map((extra) => extra.name),
}
writeFileSync(path.join(outDir, 'artifact.json'), `${JSON.stringify(artifact, null, 2)}\n`)

console.log(`✔ ${platform}: ${chosen.name} (${formatSize(artifact.size)}), 版本 ${version} 已校验`)
for (const extra of extras) console.log(`  附加产物: ${extra.name}`)
console.log(`  输出目录: ${outDir}`)

function collectExtras(spec, version) {
  if (!spec.extra) return []
  const dirs = [path.join(targetRoot, spec.extra.bundleDir)]
  if (spec.extra.tripleBundleDir) {
    dirs.push(path.join(targetRoot, spec.extra.tripleBundleDir))
  }
  const found = []
  for (const dir of dirs) {
    if (!existsSync(dir)) continue
    for (const name of readdirSync(dir)) {
      if (!spec.extra.match(name)) continue
      if (!name.includes(`_${version}_`)) continue
      const file = path.join(dir, name)
      if (statSync(file).isFile()) found.push({ file, name })
    }
  }
  return found
}

function sha256(file) {
  const hash = createHash('sha256')
  hash.update(readFileSync(file))
  return hash.digest('hex')
}

function formatSize(bytes) {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KiB`
  return `${(bytes / 1024 / 1024).toFixed(1)} MiB`
}
