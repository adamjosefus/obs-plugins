// Builds the setup wizard from plugins already packed by package.ts.
// usage: bun scripts/installer.ts <macos|windows>
import { $ } from "bun";
import { mkdir, rm } from "node:fs/promises";
import { resolve } from "node:path";

type Language = "en" | "cs";
type Plugin = { name: string; title: string; description: Record<Language, string> };

const root = resolve(import.meta.dir, "..");
const work = `${root}/dist/installer`;

const plugins: Plugin[] = [
  { name: "fast-blur", title: "Fast Blur", description: { en: "Blur for any source or scene.", cs: "Rozostření zdroje nebo scény." } },
  {
    name: "sound-desk",
    title: "Sound Desk",
    description: { en: "Equalizer and compressor with a panel.", cs: "Ekvalizér a kompresor s panelem." },
  },
];

/** What the last page of the wizard says. */
const notes: Record<Language, string[]> = {
  en: [
    "Start OBS. The plugins load on their own.",
    "Fast Blur: right-click a source, then Filters → Effect Filters → + → Fast Blur.",
    "Sound Desk: open Docks → Custom Browser Docks, name it Sound Desk and enter the URL http://127.0.0.1:47830",
  ],
  cs: [
    "Spusťte OBS. Pluginy se načtou samy.",
    "Fast Blur: klikněte pravým tlačítkem na zdroj, pak Filtry → Filtry efektů → + → Fast Blur.",
    "Sound Desk: otevřete Doky → Vlastní doky prohlížeče, zadejte název Sound Desk a URL http://127.0.0.1:47830",
  ],
};
const languages = Object.keys(notes) as Language[];

const packageId = (name: string) => `com.adamjosefus.obs-plugins.${name}.pkg`;

const notesHtml = (lines: string[]) => `<!DOCTYPE html>
<html><head><meta charset="utf-8"></head>
<body style="font: 13px -apple-system, sans-serif">${lines.map((line) => `<p>${line}</p>`).join("")}</body></html>
`;

// Without this, macOS may update a copy of the plugin found elsewhere on the disk and refuse to go back a version.
const componentPlist = ({ name }: Plugin) => `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<array>
	<dict>
		<key>RootRelativeBundlePath</key><string>${name}.plugin</string>
		<key>BundleIsRelocatable</key><false/>
		<key>BundleIsVersionChecked</key><false/>
		<key>BundleHasStrictIdentifier</key><true/>
		<key>BundleOverwriteAction</key><string>upgrade</string>
	</dict>
</array>
</plist>
`;

const distribution = (version: string) => `<?xml version="1.0" encoding="utf-8"?>
<installer-gui-script minSpecVersion="2">
	<title>OBS Plugins by Adam Josefus</title>
	<options customize="always" require-scripts="false" rootVolumeOnly="true" hostArchitectures="arm64,x86_64"/>
	<domains enable_currentUserHome="true" enable_localSystem="false" enable_anywhere="false"/>
	<volume-check><allowed-os-versions><os-version min="12.0"/></allowed-os-versions></volume-check>
	<conclusion file="conclusion.html" mime-type="text/html"/>
	<choices-outline>
${plugins.map(({ name }) => `		<line choice="${name}"/>`).join("\n")}
	</choices-outline>
${plugins
  .map(
    ({ name, title, description }) => `	<choice id="${name}" title="${title}" description="${description.en}">
		<pkg-ref id="${packageId(name)}"/>
	</choice>
	<pkg-ref id="${packageId(name)}" version="${version}">${name}.pkg</pkg-ref>
	<pkg-ref id="${packageId(name)}"><must-close><app id="com.obsproject.obs-studio"/></must-close></pkg-ref>`,
  )
  .join("\n")}
</installer-gui-script>
`;

/** Translates the English texts of the distribution. */
const macStrings = (language: Language) =>
  plugins.map(({ description }) => `"${description.en}" = "${description[language]}";\n`).join("");

const buildMac = async (version: string) => {
  for (const plugin of plugins) {
    const { name } = plugin;
    await mkdir(`${work}/root/${name}`, { recursive: true });
    await $`cp -R ${root}/dist/macos/${name}.plugin ${work}/root/${name}/`;
    await Bun.write(`${work}/${name}.plist`, componentPlist(plugin));
    await mkdir(`${work}/packages`, { recursive: true });
    await $`pkgbuild --root ${work}/root/${name} --component-plist ${work}/${name}.plist --identifier ${packageId(name)} --version ${version} --install-location ${"/Library/Application Support/obs-studio/plugins"} ${work}/packages/${name}.pkg`;
  }
  for (const language of languages) {
    await Bun.write(`${work}/resources/${language}.lproj/conclusion.html`, notesHtml(notes[language]));
    await Bun.write(`${work}/resources/${language}.lproj/Localizable.strings`, macStrings(language));
  }
  await Bun.write(`${work}/distribution.xml`, distribution(version));
  await $`productbuild --distribution ${work}/distribution.xml --package-path ${work}/packages --resources ${work}/resources ${root}/dist/obs-plugins-macos.pkg`;
};

const buildWindows = async (version: string) => {
  for (const language of languages) {
    // The BOM tells Inno Setup that the text is UTF-8.
    await Bun.write(`${work}/${language}.txt`, `\uFEFF${notes[language].join("\r\n\r\n")}\r\n`);
  }
  const compiler = `${process.env["ProgramFiles(x86)"]}\\Inno Setup 6\\ISCC.exe`;
  const defines = { Version: version, Files: `${root}/dist/windows`, Notes: work, Out: `${root}/dist` };
  const args = Object.entries(defines).map(([key, value]) => `/D${key}=${value.replaceAll("/", "\\")}`);
  await $`${compiler} /Qp ${args} ${resolve(root, "installer/windows.iss")}`;
};

const build = { macos: buildMac, windows: buildWindows }[Bun.argv[2] ?? ""];
if (!build) {
  console.error("usage: bun scripts/installer.ts <macos|windows>");
  process.exit(1);
}

const cargo = await Bun.file(`${root}/Cargo.toml`).text();
const version = cargo.match(/^version = "(.+)"$/m)?.[1] ?? "0.0.0";
await rm(work, { recursive: true, force: true });
await build(version);
console.log(`Built the ${Bun.argv[2]} installer ${version} into dist`);
