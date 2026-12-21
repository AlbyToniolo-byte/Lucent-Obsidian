// Checks a signed release before it goes public, the way an installed copy will (`lucent-core/src/updater.rs`):
//   node scripts/check-release.mjs <folder with the setup, .sig, .sha256 and latest.json> <version>
// The key is the updater's own PUBKEY: a release signed with any other one would be refused by every installed copy.
import { createHash, createPublicKey, verify } from "node:crypto";
import { readFileSync } from "node:fs";
import { join } from "node:path";

const [dir, version] = process.argv.slice(2);
const must = (ok, what) => {
  if (!ok) throw new Error(what);
};
const text = (f) => readFileSync(f, "utf8").trim();
const b64 = (s) => Buffer.from(s, "base64");

const source = text(new URL("../crates/lucent-core/src/updater.rs", import.meta.url));
const pub = b64(b64(source.match(/PUBKEY: &str = "([^"]+)"/)[1]).toString().split(/\r?\n/)[1]);
// minisign: 2 bytes of algorithm, 8 of key id, then the ed25519 key; the DER prefix is what Node wants before it.
const key = createPublicKey({ key: Buffer.concat([Buffer.from("302a300506032b6570032100", "hex"), pub.subarray(10)]), format: "der", type: "spki" });

const name = `LucentObsidian_${version}_x64-setup.exe`;
const setup = readFileSync(join(dir, name));
const sig = text(join(dir, `${name}.sig`));
const [, line, comment, global] = b64(sig).toString().split(/\r?\n/);
const s = b64(line);
must(s.subarray(2, 10).equals(pub.subarray(2, 10)), "signed with another key");
must(s.subarray(0, 2).toString() === "ED", "unexpected signature algorithm");
must(verify(null, createHash("blake2b512").update(setup).digest(), key, s.subarray(10)), "bad signature");
must(verify(null, Buffer.concat([s.subarray(10), Buffer.from(comment.replace("trusted comment: ", ""))]), key, b64(global)), "bad trusted comment");

const hash = createHash("sha256").update(setup).digest("hex");
must(text(join(dir, `${name}.sha256`)).startsWith(hash), "the .sha256 file does not match");
const feed = JSON.parse(readFileSync(join(dir, "latest.json"), "utf8"));
const entry = feed.platforms["windows-x86_64"];
must(feed.version === version && entry.url.endsWith(`/v${version}/${name}`), "latest.json names another version");
must(entry.sha256 === hash && entry.signature === sig, "latest.json does not match the setup");
console.log(`${name}: signature, SHA-256 (${hash}) and feed ok`);
