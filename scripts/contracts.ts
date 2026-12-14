import { mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { z } from "zod";

const check = process.argv.includes("--check");
const root = "component-definitions";
const files = readdirSync(root)
  .filter((path) => /^\d+-.+\.md$/.test(path))
  .sort();
if (!files.length) throw new Error("No component definitions found");

function emit(file: string, source: string) {
  if (check) {
    if (readFileSync(file, "utf8") !== source) {
      throw new Error(file + " is out of date. Run npm run contracts.");
    }
  } else {
    writeFileSync(file, source);
  }
}

const serverNames = new Set<string>();
const typeNames = new Set<string>();
const sections = files.map((file) => {
  const doc = readFileSync(resolve(root, file), "utf8").replaceAll("\r\n", "\n");
  const blocks = [...doc.matchAll(/^```ts\n([\s\S]*?)\n```$/gm)];
  const code = blocks[0]?.[1];
  if (!code || blocks.length !== 1 || !/^## Contract$/m.test(doc)) {
    throw new Error("Expected one TypeScript contract block in " + file);
  }
  const exports = [...code.matchAll(/^export const (\w+)\s*=/gm)].map((match) => match[1]!);
  if (
    !exports.some((name) => name.endsWith("Input")) ||
    !exports.some((name) => name.endsWith("Output"))
  ) {
    throw new Error("Each component needs input and output schemas in " + file);
  }
  for (const name of exports) {
    if (typeNames.has(name)) throw new Error("Duplicate schema " + name);
    typeNames.add(name);
    if (!file.includes("-browser-")) serverNames.add(name);
  }
  return "// " + file + "\n" + code;
});

mkdirSync("contracts", { recursive: true });
const source =
  [
    '// Generated from component-definitions. Run npm run contracts.\nimport { z } from "zod";',
    ...sections,
    [...typeNames]
      .map((name) => "export type " + name + " = z.infer<typeof " + name + ">;")
      .join("\n"),
  ].join("\n\n") + "\n";
emit("contracts/index.ts", source);
const schemas = await import(pathToFileURL(resolve("contracts/index.ts")).href);
const rust = [...serverNames].map((name) => {
  const schema = z.toJSONSchema(schemas[name], { target: "draft-2020-12" });
  return JSON.stringify(name) + ":" + JSON.stringify(schema);
});
emit("contracts/server.json", "{\n" + rust.join(",\n") + "\n}\n");
console.log(
  files.length +
    " components, " +
    typeNames.size +
    " Zod schemas, " +
    rust.length +
    " Rust schemas",
);
