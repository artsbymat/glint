import { mkdirSync, readFileSync, writeFileSync, copyFileSync } from "node:fs";

const output = "rust/oracle/generated";
mkdirSync(output, { recursive: true });
const source = readFileSync(
  "packages/quartz/node_modules/@quartz-community/cname/dist/index.js",
  "utf8",
);
const cname = source.match(/^function extractDomainFromBaseUrl\(baseUrl\) \{[\s\S]*?^\}/m)?.[0];
if (!cname) throw Error("CNAME function changed in the pinned Quartz plugin.");
writeFileSync(
  `${output}/cname.ts`,
  `export ${cname.replace("(baseUrl)", "(baseUrl: string): string")}\n`,
);
// The adapter's relative Quartz import resolves from the generated directory.
copyFileSync("parity/quartz/oracle/adapters/paths.ts", `${output}/paths.ts`);
