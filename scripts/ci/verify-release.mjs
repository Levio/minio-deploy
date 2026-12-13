// 发布前校验：版本号三处一致、tag 匹配、更新配置齐全。
//
// 用法：
//   node scripts/ci/verify-release.mjs
//
// GitHub Actions 的 tag 流水线里会自动读取 GITHUB_REF_TYPE / GITHUB_REF_NAME / GITHUB_REPOSITORY；
// 本地执行时没有这些变量，只校验版本号和配置。
import { readFileSync } from 'node:fs'
import path from 'node:path'
import { root, fail } from './lib.mjs'

const SEMVER = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/
const errors = []

function check(ok, message) {
  if (!ok) errors.push(message)
}

/** 读文件，同时拒绝带 BOM 的文件（BOM 会让 JSON/TOML 解析和 updater 直接出错）。 */
function readText(rel) {
  const abs = path.join(root, rel)
  let buf
  try {
    buf = readFileSync(abs)
  } catch (e) {
    fail(`读不到 ${rel}: ${e.message}`)
  }
  if (buf.length >= 3 && buf[0] === 0xef && buf[1] === 0xbb && buf[2] === 0xbf) {
    errors.push(`${rel} 带 UTF-8 BOM，会让 JSON 解析失败`)
  }
  return buf.toString('utf8')
}

function parseJson(rel) {
  const text = readText(rel)
  try {
    return JSON.parse(text)
  } catch (e) {
    fail(`${rel} 不是合法 JSON: ${e.message}`)
  }
}

// ---------- 1. 版本号三处一致 ----------
const pkg = parseJson('package.json')
const conf = parseJson('src-tauri/tauri.conf.json')
const cargo = readText('src-tauri/Cargo.toml')

const cargoVersion = cargo.match(/^version\s*=\s*"([^"]+)"/m)?.[1]
const version = pkg.version

check(!!version && SEMVER.test(version), `package.json version 不合法: ${version}`)
check(conf.version === version, `src-tauri/tauri.conf.json version=${conf.version} 与 package.json=${version} 不一致`)
check(cargoVersion === version, `src-tauri/Cargo.toml version=${cargoVersion} 与 package.json=${version} 不一致`)

// ---------- 2. tag 与版本号匹配（tag 流水线才检查） ----------
const refType = process.env.GITHUB_REF_TYPE
const refName = process.env.GITHUB_REF_NAME
if (refType === 'tag' && refName) {
  check(refName === `v${version}`, `tag ${refName} 与版本号不一致，应为 v${version}（先提交版本号再打 tag）`)
}

// ---------- 3. 更新相关配置 ----------
check(conf.bundle?.active === true, 'tauri.conf.json: bundle.active 必须为 true')
check(
  conf.bundle?.createUpdaterArtifacts === true,
  'tauri.conf.json: bundle.createUpdaterArtifacts 必须为 true，否则不会生成 .sig / app.tar.gz',
)
check(
  typeof conf.plugins?.updater?.pubkey === 'string' && conf.plugins.updater.pubkey.trim().length > 0,
  'tauri.conf.json: plugins.updater.pubkey 为空',
)

const endpoints = conf.plugins?.updater?.endpoints
check(Array.isArray(endpoints) && endpoints.length > 0, 'tauri.conf.json: plugins.updater.endpoints 未配置')
for (const endpoint of endpoints ?? []) {
  check(
    /^https:\/\/github\.com\/[^/]+\/[^/]+\/releases\/latest\/download\/latest\.json$/.test(endpoint),
    `updater endpoint 必须指向 GitHub Release 的 latest.json，实际: ${endpoint}`,
  )
  const repo = process.env.GITHUB_REPOSITORY
  if (repo) {
    check(endpoint.includes(`github.com/${repo}/`), `updater endpoint 与当前仓库 ${repo} 不一致: ${endpoint}`)
  }
}

// ---------- 输出 ----------
if (errors.length > 0) {
  fail(`发布校验未通过（${errors.length} 项）：\n  - ${errors.join('\n  - ')}`)
}

console.log(`✔ 发布校验通过：版本 ${version}${refType === 'tag' ? `（tag ${refName}）` : ''}`)
