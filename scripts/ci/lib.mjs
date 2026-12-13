// CI 脚本共用的小工具：仓库根目录、版本号读取、更新包签名解析。
// 只依赖 Node 内置模块，Windows / macOS / Linux 行为一致。
import { readFileSync } from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

export const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..')

/** 读取 package.json 里的版本号（三处版本号已由 verify-release.mjs 校验一致）。 */
export function readVersion() {
  const pkg = JSON.parse(readFileSync(path.join(root, 'package.json'), 'utf8'))
  return pkg.version
}

/**
 * 解析 Tauri 更新包的 `.sig` 文件。
 *
 * 文件内容是一整段 base64，解码后是 minisign 文本：
 *   untrusted comment: signature from tauri secret key
 *   RUR8...
 *   trusted comment: timestamp:... <TAB> file:<文件名> <TAB> version:<版本号>
 *   ...
 *
 * 注意：这里只做格式解析，不做密码学验签（验签由 updater 在客户端完成）。
 */
export function readSignature(sigPath) {
  const raw = readFileSync(sigPath, 'utf8').trim()
  const decoded = Buffer.from(raw, 'base64').toString('utf8')
  const version = decoded.match(/(?:^|[\t ])version:([^\t\n ]+)/)?.[1] ?? null
  const file = decoded.match(/(?:^|[\t ])file:([^\t\n ]+)/)?.[1] ?? null
  return { raw, decoded, version, file }
}

/** 统一失败出口：打印人话错误并退出，避免 CI 里只看到 exit 1 没有上下文。 */
export function fail(message) {
  console.error(`\n✖ ${message}\n`)
  process.exit(1)
}

/** 极简参数解析：支持 `--key value` 和 `--flag`。 */
export function parseArgs(argv) {
  const out = {}
  for (let i = 0; i < argv.length; i += 1) {
    const token = argv[i]
    if (!token.startsWith('--')) fail(`无法识别的参数: ${token}`)
    const key = token.slice(2)
    const next = argv[i + 1]
    if (next === undefined || next.startsWith('--')) {
      out[key] = true
    } else {
      out[key] = next
      i += 1
    }
  }
  return out
}

/** 把平台目录名映射成 Tauri updater 的 target key。 */
export const PLATFORM_TARGETS = {
  'windows-x86_64': 'windows-x86_64',
  'darwin-aarch64': 'darwin-aarch64',
  'darwin-x86_64': 'darwin-x86_64',
  'linux-x86_64': 'linux-x86_64',
}

/** 各平台构建产物相对 src-tauri 的目录与文件名规则。 */
export const PLATFORM_ARTIFACTS = {
  'windows-x86_64': {
    bundleDir: 'release/bundle/nsis',
    match: (name) => name.endsWith('-setup.exe'),
  },
  'darwin-aarch64': {
    bundleDir: 'release/bundle/macos',
    tripleBundleDir: 'aarch64-apple-darwin/release/bundle/macos',
    match: (name) => name.endsWith('.app.tar.gz'),
    // 首次安装用的 DMG（自动更新仍然走上面 app.tar.gz，dmg 不参与 updater）
    extra: {
      bundleDir: 'release/bundle/dmg',
      tripleBundleDir: 'aarch64-apple-darwin/release/bundle/dmg',
      match: (name) => name.endsWith('.dmg'),
    },
  },
  'darwin-x86_64': {
    bundleDir: 'release/bundle/macos',
    tripleBundleDir: 'x86_64-apple-darwin/release/bundle/macos',
    match: (name) => name.endsWith('.app.tar.gz'),
    extra: {
      bundleDir: 'release/bundle/dmg',
      tripleBundleDir: 'x86_64-apple-darwin/release/bundle/dmg',
      match: (name) => name.endsWith('.dmg'),
    },
  },
  'linux-x86_64': {
    bundleDir: 'release/bundle/deb',
    match: (name) => name.endsWith('.deb'),
    // deb 的自动更新依赖 pkexec/sudo 安装；Tauri 生成 .sig 就进 updater 清单，
    // 没生成就只作为手动安装包发布。
    signature: 'optional',
  },
}
