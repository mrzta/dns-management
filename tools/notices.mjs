// Collects the licences of everything that ships with the app.
//   node tools/notices.mjs path/to/cloudflare-api-schemas-LICENSE > THIRD-PARTY-NOTICES.txt
import { execFileSync } from "node:child_process";
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";

const run = (...args) => execFileSync("cargo", args, { cwd: "core", encoding: "utf8", maxBuffer: 1 << 28 });
const used = new Set(run("tree", "--edges", "normal", "--prefix", "none", "--format", "{p}", "--target", "x86_64-pc-windows-msvc").split("\n").map((l) => l.trim().split(" ").slice(0, 2).join(" ")));
const out = ["This app includes the following third-party software.\n"];
const add = (title, text) => out.push(`${"=".repeat(70)}\n${title}\n${"=".repeat(70)}\n${text.replace(/\r/g, "").trim()}\n`);
add("Cloudflare API Schemas (feature list), BSD-3-Clause\nhttps://github.com/cloudflare/api-schemas", readFileSync(process.argv[2], "utf8"));
for (const p of JSON.parse(run("metadata", "--format-version", "1")).packages) {
  if (!used.has(`${p.name} v${p.version}`) || p.name === "dnscore") continue;
  const dir = dirname(p.manifest_path);
  const files = readdirSync(dir).filter((f) => /^(licen[sc]e|copying|notice)/i.test(f) && !/\.(rs|py)$/.test(f));
  const texts = files.flatMap((f) => { try { return [readFileSync(join(dir, f), "utf8")]; } catch { return []; } });
  add(`${p.name} ${p.version}, ${p.license ?? "see below"}\n${p.repository ?? ""}`, texts.join("\n\n") || `Licensed under ${p.license}.`);
}
const home = process.env.USERPROFILE, dotnet = join(process.env.ProgramFiles, "dotnet");
const sdk = readFileSync("app/DnsManagement.csproj", "utf8").match(/Microsoft\.WindowsAppSDK" Version="([^"]+)"/)[1];
const nuget = join(home, ".nuget", "packages", "microsoft.windowsappsdk", sdk);
add(`Microsoft Windows App SDK ${sdk}`, readdirSync(nuget).filter((f) => /^(license|notice)/i.test(f)).map((f) => readFileSync(join(nuget, f), "utf8")).join("\n\n"));
add(".NET runtime", readFileSync(join(dotnet, "LICENSE.txt"), "utf8") + "\n\n" + readFileSync(join(dotnet, "ThirdPartyNotices.txt"), "utf8"));
process.stdout.write(out.join("\n"));
