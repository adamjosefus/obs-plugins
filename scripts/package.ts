// Packs a built plugin into the folder layout OBS expects.
// usage: bun scripts/package.ts <macos|windows> <plugin> <binary> [<binary> for another mac arch]
import { $ } from "bun";
import { mkdir, rm } from "node:fs/promises";

type Platform = "macos" | "windows";
type Plugin = { name: string; version: string };

const infoPlist = ({ name, version }: Plugin) => `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleIdentifier</key><string>com.adamjosefus.obs-plugins.${name}</string>
	<key>CFBundleName</key><string>${name}</string>
	<key>CFBundleExecutable</key><string>${name}</string>
	<key>CFBundlePackageType</key><string>BNDL</string>
	<key>CFBundleShortVersionString</key><string>${version}</string>
	<key>CFBundleVersion</key><string>${version}</string>
	<key>LSMinimumSystemVersion</key><string>12.0</string>
</dict>
</plist>
`;

const packMac = async (out: string, plugin: Plugin, binaries: string[]) => {
  const bundle = `${out}/${plugin.name}.plugin`;
  await mkdir(`${bundle}/Contents/MacOS`, { recursive: true });
  await mkdir(`${bundle}/Contents/Resources`, { recursive: true });
  await Bun.write(`${bundle}/Contents/Info.plist`, infoPlist(plugin));
  await $`lipo -create ${binaries} -output ${bundle}/Contents/MacOS/${plugin.name}`;
  await $`codesign --force --sign - ${bundle}`;
};

const packWindows = async (out: string, plugin: Plugin, [binary]: string[]) => {
  await Bun.write(`${out}/${plugin.name}/bin/64bit/${plugin.name}.dll`, Bun.file(binary!));
};

const [platform, name, ...binaries] = Bun.argv.slice(2);
if (!name || binaries.length === 0 || (platform !== "macos" && platform !== "windows")) {
  console.error("usage: bun scripts/package.ts <macos|windows> <plugin> <binary>...");
  process.exit(1);
}

const cargo = await Bun.file(`${import.meta.dir}/../Cargo.toml`).text();
const version = cargo.match(/^version = "(.+)"$/m)?.[1] ?? "0.0.0";
const out = `${import.meta.dir}/../dist/${platform satisfies Platform}`;
await rm(`${out}/${name}${platform === "macos" ? ".plugin" : ""}`, { recursive: true, force: true });
await mkdir(out, { recursive: true });
await (platform === "macos" ? packMac : packWindows)(out, { name, version }, binaries);
console.log(`Packed ${name} ${version} into dist/${platform}`);
