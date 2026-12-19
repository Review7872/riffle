// 将 mozillazg/phrase-pinyin-data 的 pinyin.txt 转换为 riffle-core 使用的短语词典。
// 用法：node scripts/import-phrases.mjs <source pinyin.txt> <output phrases.txt>
//
// 输出格式（UTF-8，制表符分隔，纯小写无声调，ü 写作 v）：
//   词语\tpin yin
// 同一词语出现多次时保留第一次出现的读音（词组词典给出首选读音，
// 其余读音由 pinyin crate 的多音字数据生成变体）。
import fs from "node:fs";

const [, , srcPath, dstPath] = process.argv;
if (!srcPath || !dstPath) {
  console.error("usage: node scripts/import-phrases.mjs <source> <output>");
  process.exit(1);
}

/** 带声调拼音 → 无声调小写拼音（ü → v） */
function toPlain(syllable) {
  const replaced = syllable.replace(/[üǖǘǚǜ]/g, "v");
  return [...replaced.normalize("NFD")]
    .filter((ch) => {
      const cp = ch.codePointAt(0);
      return !(cp >= 0x0300 && cp <= 0x036f);
    })
    .join("")
    .toLowerCase();
}

const lines = fs.readFileSync(srcPath, "utf8").split(/\r?\n/);
const out = [];
const seen = new Set();
let skipped = 0;

for (const raw of lines) {
  const line = raw.trim();
  if (!line || line.startsWith("#")) continue;
  const colon = line.indexOf(":");
  if (colon <= 0) {
    skipped++;
    continue;
  }
  const phrase = line.slice(0, colon).trim();
  let pinyin = line.slice(colon + 1);
  const hash = pinyin.indexOf("#");
  if (hash >= 0) pinyin = pinyin.slice(0, hash);
  const syllables = pinyin
    .trim()
    .split(/\s+/)
    .filter(Boolean)
    .map(toPlain);
  const charCount = [...phrase].length;
  if (charCount < 2 || syllables.length !== charCount) {
    skipped++;
    continue;
  }
  if (!/^[\p{Script=Han}]+$/u.test(phrase)) {
    skipped++;
    continue;
  }
  if (seen.has(phrase)) continue;
  seen.add(phrase);
  out.push(`${phrase}\t${syllables.join(" ")}`);
}

const header = [
  "# 数据来源：mozillazg/phrase-pinyin-data (https://github.com/mozillazg/phrase-pinyin-data)",
  "# 许可证：MIT License, Copyright (c) 2017 mozillazg",
  "# 由 scripts/import-phrases.mjs 生成：词语<TAB>无声调小写拼音（ü 写作 v）",
];
fs.writeFileSync(dstPath, [...header, ...out, ""].join("\n"), "utf8");
console.log(`phrases: ${out.length}, skipped: ${skipped}, bytes: ${fs.statSync(dstPath).size}`);
