import { mkdirSync } from "node:fs";
import { fileURLToPath } from "node:url";

mkdirSync(fileURLToPath(new URL("../build/vsix", import.meta.url)), {
  recursive: true,
});
