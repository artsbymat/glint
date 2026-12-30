# Glint build baseline

Cargo embeds these files as shipped product inputs. The clean build does not
run an asset compiler or look up another project checkout.

- `default.yaml` and `classic-palette.yaml` supply the configuration and palette
  used by the existing Glint renderer.
- `pack/` contains the browser CSS and JavaScript. Its manifest records the
  hashes and ownership of packed resources.
- `components/`, `styles/`, and `popover.scss` supply editable sources and
  component replacement data for the existing customization commands.
- `resources/` supplies locale data, fallback font metrics, and conditional
  runtime assets.
- `pele/` and `static/giscus/` supply diagram and comment support.

The initial browser baseline and supporting sources were adopted from the
existing Glint build at `c1e3717`, which used Quartz at
`ec55051880c91264d6fa1627448aee2d827b83e8` and its locked community plugins.
The inherited HTML hooks and asset names are part of this snapshot. Glint
maintains these inputs directly. Related notices are in `licenses/`,
`pele-LICENSE`, and the application syntax assets directory.
The renderer embeds [Plus Jakarta Sans](../src/units/og_fonts/README.md) for OG
images.
The font metric table can be regenerated with `npm ci` followed by
`node rust/prepare-font-metrics.mjs`.

Test inputs live under `fixtures/`. Generated sites and test output stay
outside this baseline.

## Native CSS migration inventory

The initial inventory had 37 SCSS files. Component sources are largely
ordinary CSS with license comments. The embedded design adds line comments
and nested rules. Base styles use breakpoint and grid maps, interpolation,
font weights, imports and a sidebar mixin. Popovers and callouts use shared
variables. The site fixture replaces callouts and adds custom styles.
Project, theme, local plugin and component loaders also accept external
SCSS, including generated plugin and component files. Watch and cache tests
exercise those paths independently of syntax highlighting.

Start with the optional tag list. Assemble its native source when enabled,
retain notices, then append component differences before global project
rules. Hash the resulting bundle. Keep project CSS intact so selector
whitespace, quoted strings and custom property token streams survive.
Move other components to explicit source order before retiring the packed
stylesheet and the old replacement metadata.
