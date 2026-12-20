const { readFileSync } = require("node:fs");
const { pathToFileURL } = require("node:url");
const { Console } = require("node:console");

// Standard output carries a single JSON result.
globalThis.console = new Console(process.stderr);

async function run() {
  const { hook, page, options, input } = JSON.parse(readFileSync(0, "utf8"));
  const plugin = await import(pathToFileURL(process.argv[1]).href);
  if (typeof plugin[hook] !== "function") {
    throw new TypeError(`Expected a named export ${hook}`);
  }
  const result = await plugin[hook](input, { page, options });
  const output = JSON.stringify(result);
  if (output === undefined) {
    throw new TypeError("The hook must return a JSON value");
  }
  process.stdout.write(output);
}

run().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
