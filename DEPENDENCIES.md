# Web Dependencies

Why each runtime and dev dependency in `web/package.json` is used instead of hand-rolling:

- `react`, `react-dom` (`@types/react`, `@types/react-dom`): Component model, state, and concurrent DOM rendering for the decoupled UI.
- `lucide-react`: Consistent, tree-shaken vector icon set matching the OpenPencil design.
- `vite`, `@vitejs/plugin-react`: Fast ESM dev server (`/api` proxy) and production bundler.
- `tailwindcss`, `@tailwindcss/vite`: Utility CSS with CSS variable tokens (`tokens.css`) matching the OpenPencil theme.
- `typescript`, `@types/node`: Static type checking against `docs/contracts/http-api.md`.
- `eslint`, `@eslint/js`, `typescript-eslint`, `eslint-plugin-react-hooks`: Standard lint and React hook safety checks.
- `vitest`, `jsdom`, `@testing-library/react`, `@testing-library/jest-dom`: Fast headless DOM component and contract tests.
- `storybook`, `@storybook/react-vite`, `@storybook/addon-docs`, `@storybook/addon-mcp`: Local component catalog, autodocs, interaction tests, and MCP inspection.
