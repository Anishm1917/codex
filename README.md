# Save Walter White

A fan-made tribute recreation of **SaveWalterWhite.com** — the donation website
that Walter White Jr. (Flynn) builds in AMC's *Breaking Bad* to raise money for
his father's cancer treatment.

> "My dad is a hero." — Walter White Jr.

## What it is

A small, dependency-free static website that captures the earnest, homemade
spirit of the site from the show:

- A heartfelt plea from Walt's son
- A donation form with preset and custom amounts
- A live fundraising progress bar (toward the famous **$737,000** goal)
- A wall of supporter messages
- A thank-you confirmation for every donation

Everything runs client-side. Donation totals are persisted in `localStorage`,
so the progress bar remembers contributions between visits on the same browser.

## Running it

No build step or dependencies required. Just open the page:

```bash
# from the project root
python3 -m http.server 8000
# then visit http://localhost:8000
```

Or simply open `index.html` directly in a browser.

## Files

| File         | Purpose                                  |
| ------------ | ---------------------------------------- |
| `index.html` | Page structure and content               |
| `styles.css` | Styling (the homemade-but-heartfelt look)|
| `script.js`  | Donation form, progress bar, messages    |

## Disclaimer

This is a **fan-made tribute** inspired by the television series *Breaking Bad*.
It is for entertainment and educational purposes only and does **not** collect
real donations or process any payments.
