// 跨平台构建包装：跑 `pnpm tauri build --bundles ...`，把输出同时写到终端和 build.log，
// 并在构建失败 / 签名私钥与配置的公钥不匹配时让流水线失败。
//
// 为什么不用 PowerShell 的 `2>&1 | Tee-Object`：GitLab Windows runner 上编码和
// $LASTEXITCODE 的传递都很容易出坑，统一用 Node 包装最稳。
//
// 用法：
//   node scripts/ci/build.mjs --bundles nsis   # Windows
//   node scripts/ci/build.mjs --bundles app    # macOS
import { spawn } from 'node:child_process'
import { createWriteStream, readFileSync } from 'node:fs'
import path from 'node:path'
import { fail, parseArgs } from './lib.mjs'

const args = parseArgs(process.argv.slice(2))
const bundles = String(args.bundles ?? '')
if (!/^[a-z]+(,[a-z]+)*$/.test(bundles)) {
  fail('用法: node scripts/ci/build.mjs --bundles nsis|app|app,dmg')
}

const pnpm = process.platform === 'win32' ? 'pnpm.cmd' : 'pnpm'
const command = `${pnpm} tauri build --bundles ${bundles}`
const logPath = path.resolve(process.cwd(), 'build.log')
const log = createWriteStream(logPath)

console.log(`$ ${command}`)

const child = spawn(command, { shell: true, stdio: ['ignore', 'pipe', 'pipe'], env: process.env })

child.stdout.on('data', (chunk) => {
  process.stdout.write(chunk)
  log.write(chunk)
})
child.stderr.on('data', (chunk) => {
  process.stderr.write(chunk)
  log.write(chunk)
})

child.on('error', (error) => {
  log.end()
  fail(`启动构建失败: ${error.message}`)
})

child.on('close', (code) => {
  log.end(() => {
    const output = readFileSync(logPath, 'utf8')
    if (code !== 0) {
      fail(`tauri build 失败（exit ${code}），完整日志见 ${logPath}`)
    }
    if (output.includes('does not match the public key')) {
      fail(
        '签名私钥与 src-tauri/tauri.conf.json 里的 plugins.updater.pubkey 不匹配。\n' +
          '用错误的私钥产出的 .sig 客户端无法验证，更新会全部失败。请换成当初生成 pubkey 的那把私钥。',
      )
    }
    console.log(`\n✔ 构建完成（bundles=${bundles}）`)
  })
})
