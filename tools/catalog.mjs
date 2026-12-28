// Turns Cloudflare's OpenAPI spec into the compact list of features the app ships with.
//   node tools/catalog.mjs openapi.json core/catalog.json
// Spec: https://github.com/cloudflare/api-schemas
import { readFileSync, writeFileSync } from "node:fs";

const [specFile, outFile] = process.argv.slice(2);
const spec = JSON.parse(readFileSync(specFile, "utf8"));
const METHODS = ["get", "post", "put", "patch", "delete"];

const resolve = (node) => {
  for (let i = 0; node?.$ref && i < 20; i++) node = node.$ref.slice(2).split("/").reduce((o, k) => o?.[k.replace(/~1/g, "/").replace(/~0/g, "~")], spec);
  return node ?? {};
};
const short = (text, max) => {
  const line = (text ?? "").replace(/\[([^\]]+)\]\([^)]+\)/g, "$1").replace(/[`*]/g, "").replace(/\s+/g, " ").trim();
  return line.length > max ? line.slice(0, max - 3).trimEnd() + "..." : line;
};

/** A starting point for the request body: required fields, or the first few when none are required. */
function sample(schema, depth = 0) {
  schema = resolve(schema);
  if (schema.allOf) {
    const parts = schema.allOf.map(resolve);
    schema = { ...schema, ...Object.assign({}, ...parts), properties: Object.assign({}, schema.properties, ...parts.map((p) => p.properties)), required: [...(schema.required ?? []), ...parts.flatMap((p) => p.required ?? [])] };
  }
  const choice = schema.oneOf ?? schema.anyOf;
  if (choice && !schema.properties) return sample(choice[0], depth);
  if (schema.default !== undefined) return schema.default;
  if (schema.enum) return schema.enum[0];
  if (schema.properties) {
    if (depth > 3) return {};
    const names = Object.keys(schema.properties).filter((n) => !resolve(schema.properties[n]).readOnly);
    const required = names.filter((n) => schema.required?.includes(n));
    return Object.fromEntries((required.length ? required : depth > 1 ? [] : names.slice(0, 6)).map((n) => [n, sample(schema.properties[n], depth + 1)]));
  }
  const example = schema.example;
  if (example !== undefined && JSON.stringify(example).length < 200 && !/PRIVATE KEY/.test(JSON.stringify(example))) return example;
  const type = Array.isArray(schema.type) ? schema.type[0] : schema.type;
  if (type === "array") return depth > 3 ? [] : [sample(schema.items, depth + 1)];
  return { string: "", integer: 0, number: 0, boolean: false, object: {} }[type] ?? null;
}

/** Spending money and payment details stay on Cloudflare's website. core/tests/client.rs checks this. */
function isPaid(method, path, groups) {
  if (/billing|payment|invoice|monetization|pay-per-|planetscale|usage-model|\/trial$/i.test(path)) return true;
  if (method === "get") return false;
  if (path.includes("/registrar")) return !path.endsWith("-check");
  return groups.includes("Billing Write") || (/\/subscriptions?(\/|$)/.test(path) && !path.includes("/event_subscriptions/"));
}

const operations = [];
for (const [path, item] of Object.entries(spec.paths)) {
  for (const method of METHODS) {
    const op = item[method];
    if (!op || op.deprecated || isPaid(method, path, op["x-api-token-group"] ?? [])) continue;
    const parameters = [...(item.parameters ?? []), ...(op.parameters ?? [])].map(resolve);
    const content = resolve(op.requestBody).content ?? {};
    const json = content["application/json"];
    const wanted = method === "get" ? /Read$/ : /(Write|Edit|Admin|Purge|Revoke)$/;
    const groups = (op["x-api-token-group"] ?? []).filter((g) => typeof g === "string");
    const matching = groups.filter((g) => wanted.test(g));
    const entry = { method: method.toUpperCase(), path, title: short(op.summary, 90) || path, group: op.tags?.[0] ?? "Other" };
    const help = short(op.description, 220);
    if (help && help !== entry.title) entry.help = help;
    const query = parameters.filter((p) => p.in === "query" && p.name).map((p) => ({ name: p.name, ...(p.required && { required: true }), ...(short(p.description, 100) && { help: short(p.description, 100) }) }));
    if (query.length) entry.query = query;
    if (json) entry.body = sample(json.schema);
    if (entry.body && !Array.isArray(entry.body)) delete entry.body.plan; // changing plans costs money too
    else if (Object.keys(content).length) entry.upload = true; // needs a file or a special format
    if (groups.length) entry.needs = groups.length > 12 ? [] : (matching.length ? matching : groups).sort((a, b) => a.length - b.length).slice(0, 3);
    operations.push(entry);
  }
}
operations.sort((a, b) => a.group.localeCompare(b.group, "en") || a.path.localeCompare(b.path, "en") || METHODS.indexOf(a.method.toLowerCase()) - METHODS.indexOf(b.method.toLowerCase()));
writeFileSync(outFile, `[\n${operations.map((o) => JSON.stringify(o)).join(",\n")}\n]\n`);
console.log(`${operations.length} operations in ${new Set(operations.map((o) => o.group)).size} groups`);
