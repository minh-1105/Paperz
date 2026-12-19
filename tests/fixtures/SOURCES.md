# Test fixture sources

Every fixture paper must have a license that permits redistribution (e.g. CC-BY). List each one here.

| File | Source (URL / arXiv ID) | License |
|---|---|---|
| `latex/synthetic-short/` | Synthetic paper written for this repo (not a real publication) | CC0-1.0 |
| `latex/synthetic-drawings/` | Synthetic paper written for this repo (not a real publication): figures drawn with TikZ, pgfplots, forest and `picture` | CC0-1.0 |
| `pdf/synthetic-two-column/` | Synthetic paper written for this repo (not a real publication): `main.pdf` is `main.tex` built with pdfLaTeX | CC0-1.0 |
| `pdf/synthetic-figure/` | Synthetic paper written for this repo (not a real publication): `main.pdf` is `main.tex` built with pdfLaTeX, including the pgfplots plot `figure.pdf` (from `figure.tex`) | CC0-1.0 |
| `pdf/synthetic-raster/` | Synthetic paper written for this repo (not a real publication): `main.pdf` is `main.tex` built with XeLaTeX, including `figure.png`, a picture of `pdf/synthetic-figure/figure.pdf` (also kept there, for picture figures of LaTeX papers) | CC0-1.0 |
| `pdf/synthetic-tables/` | Synthetic paper written for this repo (not a real publication): `main.pdf` is `main.tex` built with pdfLaTeX, including `table-drawing.pdf` (from `table-drawing.tex`) | CC0-1.0 |
| `arxiv/*.xml` | Synthetic arXiv API (Atom) responses written for this repo, modeled on the public API format; the paper they describe is `latex/synthetic-short/` | CC0-1.0 |
| `latex/arxiv-2406.02449/` | Henry Conklin and Kenny Smith, "Representations as Language: An Information-Theoretic Framework for Interpretability", <https://arxiv.org/abs/2406.02449>. Files are unmodified; unused files, style files and every image except `visuals/cover_fig.png` were left out | [CC-BY-4.0](http://creativecommons.org/licenses/by/4.0/) (license field of arXiv's OAI-PMH record, checked 2026-12-14) |
| `pmc-13624498/` | Raphael Mutua et al., "Surveillance-Driven Machine Learning for Prediction of Antimicrobial Susceptibility: An Explainable Modeling Framework using the Pfizer ATLAS Dataset (2004 - 2023)", Wellcome Open Res. 2026;11:393, PMC13624498, doi:10.12688/wellcomeopenres.26477.1. `article.xml` and `version.json` are unmodified files from the PMC Article Datasets (`s3://pmc-oa-opendata/PMC13624498.1/`), `list.xml` is that bucket's listing for the article, `openalex.json` the OpenAlex API record (fields `id,doi,title,authorships,ids,best_oa_location`), all fetched 2026-12-16 | [CC-BY-4.0](https://creativecommons.org/licenses/by/4.0/) (license of the article, `license_code` in `version.json`); OpenAlex data is CC0 |
