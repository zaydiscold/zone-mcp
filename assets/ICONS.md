# Icons

The line icons on zone's pages (`index.html` and `flash.html`) are from
[Tabler Icons](https://tabler.io/icons) 3.54, drawn on Tabler's 24px grid with a 2px round stroke
in `currentColor`. They are written into the pages as SVG paths, so they work with no network and
no build step. The history page keeps them in its `ICONS` table; Flash has them inline.

| Where | Tabler icon |
|---|---|
| Dictations | `waveform` |
| Notes | `note` |
| Meetings | `users` |
| Clips | `clipboard-text` |
| Done | `check` (drawn at 3px so it reads in the 11px checkbox) |
| Copy | `copy` |
| Export | `upload` |
| Remove, Unpair | `trash` |
| Select | `square` |
| Rename | `pencil` |
| Phone menu | `chevron-down` |
| Back, months | `chevron-left`, `chevron-right` |
| Settings | `settings` |
| Home | `home` |
| Stats | `chart-bar` |
| History | `clock` |
| Phones | `device-mobile` |
| Search | `search` |
| Flash | `bolt` |
| Flash camera | `camera` (1.5px at its 40px size) |
| Flash, phone to library | `chevrons-right` |
| Flash finished, failed | `circle-check`, `circle-x` (the mark path is swapped in place) |
| Flash hint | `info-circle` |

To add one, copy the inner paths from the icon's SVG on tabler.io and drop the `fill`, `stroke`
and `stroke-width` attributes: the page's `<svg>` sets them for every icon.

## License

Tabler Icons is under the MIT License:

```
MIT License

Copyright (c) 2020-2026 Paweł Kuna

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
