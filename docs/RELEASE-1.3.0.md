# Meritline v1.3.0

Every achievement matters.

## What's new

- Xbox Series X|S and PlayStation 4/5 notification styles, rendered in an isolated WebView2 host.
- Console-specific notification audio, configurable volume and responsive preloaded renderer.
- Improved Xbox notification positioning and red Rare style.
- Preserved native Meritline notification style; removed the legacy console visual fallback.
- Updated overlay settings and retained existing local achievement progress.

## Known limitations

- Console styles require WebView2 Runtime and compatible renderer assets.
- Experimental DualShock 4 / DS4Windows support and PlayStation input blocking are included (FIX13); hardware compatibility is not yet confirmed. HidHide and virtual Guide mapping may affect detection.
- A renderer failure may skip a console notification without affecting saved achievement progress.

Release candidate notes: publish only after the consolidated build passes tests and asset redistribution rights are cleared.
