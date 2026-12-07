// Builds a signed Redflow installer and, with --publish, puts it on GitHub as a release
// that installed copies of Redflow will find.
//
//   node scripts/release.mjs --notes "What changed"            builds and checks, publishes nothing
//   node scripts/release.mjs --notes "What changed" --publish  also creates the GitHub release
//
// The private signing key stays in %USERPROFILE%\.tauri\redflow-updater.key and is never uploaded.
// The phone app is built too, signed with %USERPROFILE%\.tauri\redflow-android.jks (its password is in
// redflow-android.properties beside it), and listed in latest.json under "android" for phones to find.
// Raise "version" in src-tauri/tauri.conf.json before each release.

import { execFileSync, execSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const REPO = "andrecomandulli/redflow";
const KEY = path.join(os.homedir(), ".tauri", "redflow-updater.key");
const root = path.resolve(path.dirname(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1")), "..");

const args = process.argv.slice(2);
const publish = args.includes("--publish");
const notesAt = args.indexOf("--notes");
const notes = notesAt >= 0 ? args[notesAt + 1] : "";
const stop = (message) => { console.error(`\n${message}`); process.exit(1); };

if (!notes) stop('Add a short note about what changed: --notes "..."');
if (!fs.existsSync(KEY)) stop(`The signing key is missing: ${KEY}. Restore it from your backup.`);
const PHONE_KEY = path.join(os.homedir(), ".tauri", "redflow-android.properties");
if (!fs.existsSync(PHONE_KEY)) stop(`The phone signing key is missing: ${PHONE_KEY} (and redflow-android.jks). Restore them from your backup.`);
const ANDROID_SDK = process.env.ANDROID_HOME || path.join(process.env.LOCALAPPDATA ?? "", "Android", "Sdk");
const JAVA_HOME = "C:/Program Files/Android/Android Studio/jbr";

const config = JSON.parse(fs.readFileSync(path.join(root, "src-tauri", "tauri.conf.json"), "utf8"));
const version = config.version;
const tag = `v${version}`;
const run = (command) => execSync(command, { cwd: root, stdio: "inherit" });
const read = (command) => execSync(command, { cwd: root }).toString().trim();

if (publish) {
  if (read("git status --porcelain")) stop("Save (commit) every change before publishing.");
  if (read(`git tag --list ${tag}`)) stop(`Version ${version} was already released. Raise "version" in tauri.conf.json.`);
}

console.log(`Building Redflow ${version}…`);
execSync("npm run tauri build", {
  cwd: root,
  stdio: "inherit",
  env: { ...process.env, TAURI_SIGNING_PRIVATE_KEY: fs.readFileSync(KEY, "utf8"), TAURI_SIGNING_PRIVATE_KEY_PASSWORD: "" },
});

const bundle = path.join(root, "src-tauri", "target", "release", "bundle", "nsis");
const installer = `Redflow_${version}_x64-setup.exe`;
const signature = path.join(bundle, `${installer}.sig`);
if (!fs.existsSync(signature)) stop(`The signature ${signature} wasn't made.`);

// The phone app, for ordinary (arm64) Android phones.
console.log(`\nBuilding Redflow ${version} for Android phones…`);
execSync("npm run tauri android build -- --apk --target aarch64 --ci", {
  cwd: root,
  stdio: "inherit",
  env: { ...process.env, JAVA_HOME },
});
const built = path.join(root, "src-tauri", "gen", "android", "app", "build", "outputs", "apk", "universal", "release", "app-universal-release.apk");
if (!fs.existsSync(built)) stop(`The phone app ${built} wasn't made.`);
const phoneApp = `Redflow_${version}_android-arm64.apk`;
fs.copyFileSync(built, path.join(bundle, phoneApp));
// A phone takes an update only from the same key, so never ship one signed any other way.
const tools = fs.readdirSync(path.join(ANDROID_SDK, "build-tools")).sort().pop();
const certs = execFileSync(path.join(ANDROID_SDK, "build-tools", tools, "apksigner.bat"),
  ["verify", "--print-certs", path.join(bundle, phoneApp)], { env: { ...process.env, JAVA_HOME }, shell: true }).toString();
if (!certs.includes("CN=Redflow")) stop("The phone app isn't signed with Redflow's phone key.");
const phoneHash = crypto.createHash("sha256").update(fs.readFileSync(path.join(bundle, phoneApp))).digest("hex");

// The file installed copies read to learn about the newest version.
const latest = {
  version,
  notes,
  pub_date: new Date().toISOString(),
  platforms: {
    "windows-x86_64": {
      signature: fs.readFileSync(signature, "utf8").trim(),
      url: `https://github.com/${REPO}/releases/download/${tag}/${installer}`,
    },
  },
  // Read by the phone (src-tauri/src/phone/updates.rs). Kept out of "platforms", where the PC's updater
  // expects a signature on every entry.
  android: {
    aarch64: { url: `https://github.com/${REPO}/releases/download/${tag}/${phoneApp}`, sha256: phoneHash },
  },
};
const latestFile = path.join(bundle, "latest.json");
fs.writeFileSync(latestFile, JSON.stringify(latest, null, 2) + "\n");
console.log(`\nReady: ${path.join(bundle, installer)}\nPhone app: ${path.join(bundle, phoneApp)}\nUpdate file: ${latestFile}`);

if (!publish) {
  console.log("\nNothing was published. Run again with --publish to release it.");
  process.exit(0);
}

run("git push origin HEAD");
execFileSync("gh", ["release", "create", tag, path.join(bundle, installer), path.join(bundle, phoneApp), latestFile,
  "--repo", REPO, "--title", `Redflow ${version}`, "--notes", notes, "--target", read("git rev-parse HEAD")],
  { cwd: root, stdio: "inherit" });
run("git fetch --tags --quiet");
console.log(`\nReleased Redflow ${version}. Installed copies will offer it within a few hours, or at their next start.`);
