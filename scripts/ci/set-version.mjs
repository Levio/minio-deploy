// 一处改版本号：同步 package.json / src-tauri/tauri.conf.json / src-tauri/Cargo.toml。
// CI 与本地都能用，避免在 Windows PowerShell / macOS 上各写一套。
//
// 用法：
//   node scripts/ci/set-version.mjs 0.1.6
//
// 设计要点（与 release.ps1 保持一致，避免踩过的坑复发）：
//   - 用正则只替换版本号那一行，不让 JSON 被重新格式化（否则产生大量无意义 diff）
//   - 写 UTF-8 无 BOM（BOM 会让 JSON 解析失败、updater 读 latest.json 失败）
//   - 写完立刻回读校验
import { readFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { root, fail } from './lib.mjs'

const version = process.argv[2]
if (!version) fail('用法: node scripts/ci/set-version.mjs <版本号>，例如 0.1.6')
if (!/^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/.test(version)) {
  fail(`版本号不合法: ${version}（需符合 SemVer，例如 0.1.6 或 0.2.0-rc.1）`)
}

const targets = [
  { file: 'package.json', pattern: /("version"\s*:\s*")[^"]+(")/ },
  { file: 'src-tauri/tauri.conf.json', pattern: /("version"\s*:\s*")[^"]+(")/ },
  { file: 'src-tauri/Cargo.toml', pattern: /^(version\s*=\s*")[^"]+(")/m },
]

for (const target of targets) {
  const abs = path.join(root, target.file)
  const text = readFileSync(abs, 'utf8')
  if (!target.pattern.test(text)) fail(`未能在 ${target.file} 中定位版本号（检查文件格式）`)
  const next = text.replace(target.pattern, `$1${version}$2`)
  if (next !== text) writeFileSync(abs, next, 'utf8')
  console.log(`  ${target.file}: ${version}`)
}

// 回读校验：JSON 必须仍可解析，且三处版本号确实一致
for (const file of ['package.json', 'src-tauri/tauri.conf.json']) {
  const abs = path.join(root, file)
  const text = readFileSync(abs, 'utf8')
  if (text.charCodeAt(0) === 0xfeff) fail(`${file} 被写入了 BOM，会导致 JSON 解析失败`)
  if (JSON.parse(text).version !== version) fail(`${file} 回读版本号不一致`)
}
const cargo = readFileSync(path.join(root, 'src-tauri/Cargo.toml'), 'utf8')
if (cargo.match(/^version\s*=\s*"([^"]+)"/m)?.[1] !== version) fail('Cargo.toml 回读版本号不一致')

console.log(`\n✔ 版本号已更新为 ${version}`)
console.log('下一步：')
console.log('  git add -A && git commit -m "chore: 发布 v' + version + '"')
console.log('  git push')
console.log(`  git tag -a v${version} -m "更新说明" && git push origin v${version}`)
console.log('  （推 tag 后 GitHub Actions 会自动构建 Windows + macOS 并发布 Release）')
