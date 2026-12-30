// Collects the licences of everything that ships with the app.
//   node tools/notices.mjs path/to/cloudflare-api-schemas-LICENSE > THIRD-PARTY-NOTICES.txt
//   node tools/notices.mjs path/to/cloudflare-api-schemas-LICENSE android > android/app/src/main/assets/licences.txt
//   node tools/notices.mjs path/to/cloudflare-api-schemas-LICENSE ubuntu > ubuntu/licences.txt
import { execFileSync } from "node:child_process";
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";

const android = process.argv[3] === "android", ubuntu = process.argv[3] === "ubuntu";
const run = (...args) => execFileSync("cargo", args, { cwd: ubuntu ? "ubuntu" : "core", encoding: "utf8", maxBuffer: 1 << 28 });
const used = new Set(run("tree", "--edges", "normal", "--prefix", "none", "--format", "{p}", "--target", android ? "aarch64-linux-android" : ubuntu ? "x86_64-unknown-linux-gnu" : "x86_64-pc-windows-msvc").split("\n").map((l) => l.trim().split(" ").slice(0, 2).join(" ")));
const out = ["This app is open source, and includes the following software.\n"];
const add = (title, text) => out.push(`${"=".repeat(70)}\n${title}\n${"=".repeat(70)}\n${text.replace(/\r/g, "").trim()}\n`);
add("OpsDesk NS, MIT\nhttps://github.com/mrzta/dns-management", readFileSync("LICENSE", "utf8"));
add("Cloudflare API Schemas (feature list), BSD-3-Clause\nhttps://github.com/cloudflare/api-schemas", readFileSync(process.argv[2], "utf8"));
for (const p of JSON.parse(run("metadata", "--format-version", "1")).packages) {
  if (!used.has(`${p.name} v${p.version}`) || p.name === "dnscore" || p.name === "opsdesk-ns") continue;
  const dir = dirname(p.manifest_path);
  const files = readdirSync(dir).filter((f) => /^(licen[sc]e|copying|notice)/i.test(f) && !/\.(rs|py)$/.test(f));
  const texts = files.flatMap((f) => { try { return [readFileSync(join(dir, f), "utf8")]; } catch { return []; } });
  add(`${p.name} ${p.version}, ${p.license ?? "see below"}\n${p.repository ?? ""}`, texts.join("\n\n") || `Licensed under ${p.license}.`);
}
if (android) {
  // Everything AndroidX and Kotlin is under the Apache License. The build stops here if something else ever comes in.
  const tree = execFileSync("java", ["-classpath", "gradle/wrapper/gradle-wrapper.jar", "org.gradle.wrapper.GradleWrapperMain", "-q", ":app:dependencies", "--configuration", "releaseRuntimeClasspath"], { cwd: "android", encoding: "utf8", maxBuffer: 1 << 28 });
  const libraries = [...new Set([...tree.matchAll(/--- ([\w.-]+:[\w.-]+)(?::([\w.-]+))?(?: -> ([\w.-]+))?/g)].map((m) => `${m[1]} ${m[3] ?? m[2] ?? ""}`.trim()))].sort();
  const known = /^(androidx\.|org\.jetbrains\.kotlin|org\.jetbrains:annotations|org\.jspecify:|com\.google\.guava:listenablefuture)/;
  const unknown = libraries.filter((l) => !known.test(l));
  if (unknown.length || !libraries.length) throw new Error(`Look up the licence of: ${unknown.join(", ")}`);
  const apache = JSON.parse(run("metadata", "--format-version", "1")).packages.find((p) => p.name === "serde_json");
  add("Android and Kotlin libraries, Apache-2.0", `${libraries.join("\n")}\n\n${readFileSync(join(dirname(apache.manifest_path), "LICENSE-APACHE"), "utf8")}`);
  add("Fluent UI System Icons, MIT\nhttps://github.com/microsoft/fluentui-system-icons", `MIT License

Copyright (c) 2020 Microsoft Corporation

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.`);
} else if (!ubuntu) { // GTK and libadwaita come from Ubuntu's own GNOME snap
  const home = process.env.USERPROFILE, dotnet = join(process.env.ProgramFiles, "dotnet");
  const sdk = readFileSync("app/DnsManagement.csproj", "utf8").match(/Microsoft\.WindowsAppSDK" Version="([^"]+)"/)[1];
  const nuget = join(home, ".nuget", "packages", "microsoft.windowsappsdk", sdk);
  add(`Microsoft Windows App SDK ${sdk}`, readdirSync(nuget).filter((f) => /^(license|notice)/i.test(f)).map((f) => readFileSync(join(nuget, f), "utf8")).join("\n\n"));
  add(".NET runtime", readFileSync(join(dotnet, "LICENSE.txt"), "utf8") + "\n\n" + readFileSync(join(dotnet, "ThirdPartyNotices.txt"), "utf8"));
}
process.stdout.write(out.join("\n"));
