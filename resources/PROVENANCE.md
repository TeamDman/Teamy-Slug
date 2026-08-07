# Bundled rendering assets and provenance

Teamy-Slug source code is licensed under the Mozilla Public License 2.0. The
files in this directory are third-party assets and retain their own licenses.

## Embedded font

`CaskaydiaCoveNerdFontMono-Regular.ttf` is the regular monospace face from the
official Nerd Fonts v3.4.0 CascadiaCode release:

<https://github.com/ryanoasis/nerd-fonts/releases/download/v3.4.0/CascadiaCode.zip>

The font is distributed under the SIL Open Font License 1.1. The complete
license and the upstream release notes are in:

- `CaskaydiaCoveNerdFont-LICENSE.txt`
- `CaskaydiaCoveNerdFont-README.md`

The embedded bytes have this SHA-256:

```text
32aa528c1d9be2240ceac90aa05f4e554679cabeb11b93684eb24ec4930bd0ea
```

## Slug reference

Slug is the font-rendering algorithm by Eric Lengyel. The reference shader
repository and paper are:

- <https://github.com/terathon/Slug>
- <https://jcgt.org/published/0006/02/02/>
- <https://terathon.com/blog/decade-slug.html>

The required credit notice and the reference repository's dual MIT/Apache-2.0
license texts are preserved in:

- `SLUG-NOTICE`
- `SLUG-LICENSE-MIT`
- `SLUG-LICENSE-APACHE`

The renderer-neutral Rust contract in `src/slug.rs` is an original
Teamy-Slug/MPL-2.0 implementation informed by the Slug reference and the
renderer-neutral extraction in Teamy-Terminal. It does not copy the reference
shader source. Backend shaders must preserve this provenance boundary if they
adapt reference calculations.
