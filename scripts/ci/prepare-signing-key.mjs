// 把 CI 里的签名私钥变量规范化成 Tauri 能用的文件。
//
// Tauri 要求 `TAURI_SIGNING_PRIVATE_KEY` 是「minisign 私钥文本的 base64」，
// 也就是 ~/.tauri/fontend-deploy.key 这个文件的内容。实际使用中很容易搞错：
//
//   1. fontend-deploy.key        ✅ 348 字符左右，以 dW50cnVzdGVkIGNvbW1lbnQ6IHJzaWdu 开头
//   2. fontend-deploy.key.b64    ❌ 对上面又 base64 了一次（464 字符，以 ZFc1 开头）
//   3. 原始 minisign 文本         ❌ 直接是 "untrusted comment: rsign ..." 多行文本
//   4. fontend-deploy.key.pub    ❌ 公钥
//
// 这里三种私钥写法都兼容（统一转成 1），公钥直接拒绝并给出人话提示。
//
// 用法（构建前执行）：
//   node scripts/ci/prepare-signing-key.mjs
// 之后把 TAURI_SIGNING_PRIVATE_KEY 指向 <repo>/.ci/tauri.key 即可。
import { chmodSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { root, fail } from './lib.mjs'

const rawKey = (process.env.TAURI_SIGNING_PRIVATE_KEY ?? '').trim()
const password = (process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD ?? '').trim()

if (!password) {
  fail(
    '缺少 TAURI_SIGNING_PRIVATE_KEY_PASSWORD。\n' +
      '私钥必须带密码：无密码私钥在非交互环境（CI）里会卡在密码提示上，作业永远不结束。',
  )
}
if (!rawKey) {
  fail('缺少 TAURI_SIGNING_PRIVATE_KEY（私钥内容或私钥文件路径）')
}

const value = existsSync(rawKey) ? readFileSync(rawKey, 'utf8').trim() : rawKey
const material = normalize(value)

if (!material) {
  fail(
    '签名私钥变量无法识别。\n' +
      `当前值前 40 个字符：${value.slice(0, 40)}...\n` +
      '正确写法：TAURI_SIGNING_PRIVATE_KEY = ~/.tauri/fontend-deploy.key 的文件内容\n' +
      '（单行、约 348 字符、以 dW50cnVzdGVkIGNvbW1lbnQ6IHJzaWdu 开头）。\n' +
      '如果填的是 .key.b64（约 464 字符、以 ZFc1 开头）或原始 minisign 文本，本脚本会自动兼容；\n' +
      '如果填的是 .key.pub（公钥），请换成私钥。',
  )
}

const keyPath = path.join(root, '.ci', 'tauri.key')
mkdirSync(path.dirname(keyPath), { recursive: true })
// 末尾不能带换行：Tauri 对私钥 base64 解码是严格的，多一个 \n 会报
// "Invalid symbol 10, offset ..."。
writeFileSync(keyPath, material, { mode: 0o600 })
try {
  chmodSync(keyPath, 0o600)
} catch {
  // Windows 上 chmod 语义有限，忽略
}

console.log(`✔ 签名私钥已就绪: ${keyPath}`)

function normalize(input) {
  const text = input.trim()

  // 原始 minisign 文本 → 转成 Tauri 要的 base64 形式
  if (text.includes('untrusted comment:')) {
    if (text.includes('minisign public key')) return null
    return Buffer.from(text, 'utf8').toString('base64')
  }

  // 解一次：得到 minisign 文本 → 说明本来就是 .key 的内容
  const once = Buffer.from(text, 'base64').toString('utf8')
  if (once.includes('untrusted comment:')) {
    if (once.includes('minisign public key')) return null
    return text
  }

  // 解两次：得到 minisign 文本 → 说明是 .key.b64（二次编码）
  const twice = Buffer.from(once, 'base64').toString('utf8')
  if (twice.includes('untrusted comment:')) {
    if (twice.includes('minisign public key')) return null
    return once.trim()
  }

  return null
}
