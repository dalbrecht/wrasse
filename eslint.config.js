// SPDX-License-Identifier: MIT OR Apache-2.0
import js from "@eslint/js";
import security from "eslint-plugin-security";
import globals from "globals";
import tseslint from "typescript-eslint";

// One flat config for the pnpm workspace; each package's nearest tsconfig.json types its files.

export default tseslint.config(
  {
    ignores: [
      "**/dist",
      "**/coverage",
      "**/node_modules",
      "**/src/generated",
      "packages/web/wasm",
      "**/build",
      "target",
      ".cache",
      ".standards",
    ],
  },
  js.configs.recommended,
  ...tseslint.configs.strictTypeChecked,
  security.configs.recommended,
  {
    languageOptions: {
      globals: { ...globals.browser },
      parserOptions: { projectService: true, tsconfigRootDir: import.meta.dirname },
    },
  },
  {
    files: ["eslint.config.js", "tests/**/*.mjs", "scripts/**/*.mjs", "crates/*/tests/**/*.mjs"],
    ...tseslint.configs.disableTypeChecked,
  },
  {
    // Repository and package tests read committed files by paths built from the repo root or
    // import.meta.url, never user input.
    files: ["tests/**/*.mjs", "scripts/**/*.mjs", "crates/*/tests/**/*.mjs", "packages/*/tests/**/*.ts"],
    languageOptions: { globals: { ...globals.node } },
    rules: { "security/detect-non-literal-fs-filename": "off", "security/detect-non-literal-regexp": "off" },
  },
);
