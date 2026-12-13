// 生成 Tauri updater 的多平台清单 latest.json。
//
// 清单里的 URL 指向 GitHub Release 的资产：
//   https://github.com/<owner>/<repo>/releases/download/<tag>/<文件名>
// latest.json 本身也作为 Release 资产上传，updater 通过固定地址读取：
//   https://github.com/<owner>/<repo>/releases/latest/download/latest.json
//
// 用法（GitHub Actions 的 publish job）：
//   node scripts/ci/make-latest-json.mjs --release-dir release --out release/latest.json \
//     --repo "$GITHUB_REPOSITORY" --tag "$GITHUB_REF_NAME" --notes "$NOTES"
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { PLATFORM_TARGETS, fail, parseArgs, readVersion } from './lib.mjs'

const args = parseArgs(process.argv.slice(2))
const releaseDir = path.resolve(process.cwd(), args['release-dir'] ?? 'release')
const outFile = path.resolve(process.cwd(), args.out ?? path.join(releaseDir, 'latest.json'))

const version = args.version ?? readVersion()
const repo = args.repo ?? process.env.GITHUB_REPOSITORY ?? ''
const tag = args.tag ?? process.env.GITHUB_REF_NAME ?? ''

if (!/^[^/]+\/[^/]+$/.test(repo)) fail('缺少 --repo 或 GITHUB_REPOSITORY（格式 owner/repo）')
if (!tag) fail('缺少 --tag 或 GITHUB_REF_NAME')
if (tag !== `v${version}`) {
  fail(`tag ${tag} 与版本号 ${version} 不一致（应为 v${version}）`)
}

function downloadUrl(fileName) {
  return `https://github.com/${repo}/releases/download/${tag}/${encodeURIComponent(fileName)}`
}

const dirs = existsSync(releaseDir)
  ? readdirSync(releaseDir, { withFileTypes: true })
      .filter((entry) => entry.isDirectory())
      .map((entry) => entry.name)
      .sort()
  : []

const platforms = {}
for (const dirName of dirs) {
  const metaPath = path.join(releaseDir, dirName, 'artifact.json')
  if (!existsSync(metaPath)) continue
  const meta = JSON.parse(readFileSync(metaPath, 'utf8'))
  if (meta.updater === false) {
    console.log(`  跳过（手动安装资产，不进入 updater 清单）: ${dirName}`)
    continue
  }
  const target = PLATFORM_TARGETS[meta.platform]
  if (!target) fail(`未知平台 ${meta.platform}（目录 ${dirName}）`)
  if (meta.version !== version) {
    fail(`目录 ${dirName} 的产物版本是 ${meta.version}，与当前版本 ${version} 不一致`)
  }
  if (!meta.signature) fail(`目录 ${dirName} 缺少签名内容`)
  platforms[target] = { signature: meta.signature, url: downloadUrl(meta.file) }
  console.log(`  ${target}: ${meta.file}`)
}

// latest.json 是整份覆盖的，缺平台会让那部分客户端更新失败，所以必须齐全。
for (const required of ['windows-x86_64', 'darwin-aarch64']) {
  if (!platforms[required]) {
    fail(
      `latest.json 缺少平台 ${required}。\n` +
        '如果这次确实不打某个平台，请同时调整 .github/workflows/release.yml 里 publish 的 needs 和本脚本的必填平台。',
    )
  }
}

const notes = (args.notes ?? '').trim()

// Tauri 用 RFC3339；去掉毫秒。
const pubDate = new Date().toISOString().replace(/\.\d{3}Z$/, 'Z')

const ordered = { version, notes, pub_date: pubDate, platforms }

mkdirSync(path.dirname(outFile), { recursive: true })
writeFileSync(outFile, `${JSON.stringify(ordered, null, 2)}\n`, 'utf8')

console.log(`✔ 已生成 ${outFile}`)
console.log(JSON.stringify(ordered, null, 2))
