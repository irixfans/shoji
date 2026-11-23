# status-site

Builds a static status page from `origin/main`: one card per machine with its latest notebook headline and screenshot, and every notebook rendered with its images.

```sh
uv run --script tools/status-site/build.py <shoji checkout> <output dir>
python3 -m http.server 8090 --directory <output dir>
```

Re-run the build to refresh it.
