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

// 只打印长度，不打印内容；Secret 没配或配错时日志里能一眼看出是哪个为空。
console.log(`  私钥值长度=${rawKey.length}，密码长度=${password.length}`)

if (!rawKey) {
  fail(
    '缺少 TAURI_SIGNING_PRIVATE_KEY。\n' +
      '在 GitHub 仓库 Settings → Secrets and variables → Actions → Repository secrets 添加：\n' +
      '  TAURI_SIGNING_PRIVATE_KEY = ~/.tauri/fontend-deploy.key 的文件内容（约 348 字符）\n' +
      '注意要加在 Repository secrets 里；Environment secrets 只有在 workflow 指定 environment 时才可见。',
  )
}
if (!password) {
  fail(
    '缺少 TAURI_SIGNING_PRIVATE_KEY_PASSWORD。\n' +
      '在 GitHub 仓库 Settings → Secrets and variables → Actions → Repository secrets 添加：\n' +
      '  TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ~/.tauri/fontend-deploy.password.txt 的内容（32 字符，结尾不要带换行）\n' +
      '注意要加在 Repository secrets 里；Environment secrets 只有在 workflow 指定 environment 时才可见。',
  )
}
if (rawKey === password) {
  fail('TAURI_SIGNING_PRIVATE_KEY 和 TAURI_SIGNING_PRIVATE_KEY_PASSWORD 填成了同一个值，请检查两个 Secret。')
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
