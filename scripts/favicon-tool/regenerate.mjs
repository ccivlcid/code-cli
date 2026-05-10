// Regenerate the broken favicon stubs in npm/pen-pwa/dist/.
//
// Upstream haiferpencil's `public/` ships text-stub placeholders
// (`../desktop/icons/32x32.png` etc) that vite copies into `dist/` as-is.
// pen-server then serves those stubs with content-type `image/png`, so the
// browser shows a broken-image icon for the dashboard's app logo
// (AppMenu.vue:79 `<img src="/favicon-32.png">`).
//
// Fix: rasterize the valid `dist/logo.svg` (605 B, two-path pencil glyph)
// into the missing favicon sizes and overwrite the stubs in place.
//
// Run from the repo root:
//   bun run scripts/favicon-tool/regenerate.mjs
//
// Re-run after `scripts/refresh-pen-pwa.ps1` since the upstream sync
// will reintroduce the stubs.

import { Resvg } from '@resvg/resvg-js'
import { readFileSync, writeFileSync, statSync } from 'node:fs'
import { join, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const repo = join(here, '..', '..')
const dist = join(repo, 'npm', 'pen-pwa', 'dist')

const svg = readFileSync(join(dist, 'logo.svg'))

// Sizes match the index.html / manifest references.
// favicon.ico gets the 32x32 PNG bytes — every modern browser accepts
// PNG-in-ICO without a real ICONDIR header, and pen-server serves the
// file with the mime guessed from the extension regardless of contents.
const targets = [
  { name: 'favicon-32.png', size: 32 },
  { name: 'favicon-128.png', size: 128 },
  { name: 'apple-touch-icon.png', size: 180 },
  { name: 'favicon.ico', size: 32 },
]

for (const { name, size } of targets) {
  const resvg = new Resvg(svg, {
    fitTo: { mode: 'width', value: size },
    background: 'rgba(0,0,0,0)',
  })
  const png = resvg.render().asPng()
  const outPath = join(dist, name)
  writeFileSync(outPath, png)
  const { size: bytes } = statSync(outPath)
  console.log(`wrote ${name.padEnd(24)} ${size}x${size}  ${bytes} B`)
}
