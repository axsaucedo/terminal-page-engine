.DEFAULT_GOAL := help
.PHONY: help setup build built run test test-all score accept compare lint count look pictures film stop-browsers clean install start serve tests

install: setup
start serve: run
tests: test

# Every worktree shares the Python and the test data in the main checkout.
MAIN := $(shell dirname "$$(git rev-parse --path-format=absolute --git-common-dir)")
PY := $(MAIN)/tmp/venv/bin/python
# The real program behind the name python3, looked up once and only if it is needed. The name can be a script that takes long to find it.
PYTHON = $(eval PYTHON := $$(shell python3 -c 'import sys; print(sys.executable)'))$(PYTHON)
OPTIONS = $(if $(ENGINE),--engine '$(ENGINE)') $(if $(SETS),--sets $(SETS)) $(if $(DATA),--data $(DATA)) $(if $(PASSED),--passed $(PASSED)) $(if $(RESULTS),--results $(RESULTS)) $(if $(ALL),--all)

help: ## list the targets
	@grep -E '^[a-zA-Z_-]+:.*## ' $(MAKEFILE_LIST) | awk -F ':.*## ' '{printf "  %-14s %s\n", $$1, $$2}'

setup: $(PY) ## make the Python of the checks and fetch the test data, if they are missing (LISTS=dir OUT=dir for other lists)
	@$(PY) suite/setup.py $(if $(LISTS),--lists $(LISTS)) $(if $(OUT),--out $(OUT))

$(PY):
	$(PYTHON) -m venv $(MAIN)/tmp/venv
	$(PY) -m pip install --quiet playwright==1.65.2 pillow==13.0.0 || { rm -rf "$(MAIN)/tmp/venv"; echo "the Python packages could not be installed, so there is no tmp/venv"; exit 1; }
	$(PY) -m playwright install chromium firefox

build: ## build the program
	@cargo build --release

# The same without a word, before the targets that need the program.
built:
	@cargo build --release --quiet

run: built ## show a page in the terminal, or print its text into a pipe: PAGE=file or address
	@target/release/page-engine '$(or $(PAGE),suite/looks/cards.html)'

test: built ## run every check, or only SETS=tokens,tree,url,layout,pages,style,text,boxes,pictures
	@$(PY) suite/score.py test $(OPTIONS)

# Everything the project has, one piece after the other: there is one browser for all, and nothing may run beside the checks that measure time.
# Not in it, since they check nothing: compare, count and look, the tools entities.py, fetch.py, setup.py and reference.py in suite/, engine.py, which the
# checks share, docs/walkthrough/render.py and docs/film.py, which make pictures, and the scripts of the research in .github/adrs, which were tried once. The check
# of the look and that of the compare command are in make test. holdout/viewer.py and holdout/standin.py are helpers of the held checks.
# Not in it, since it needs a person: the viewer in a real terminal window. There are no tests inside src/.
test-all: build ## run every check, the held ones too, and count them (TURN='command' is put before each piece, to share the browser)
	@test -x $(PY) || { echo "$(PY) is missing: run make setup"; exit 1; }
	@$(PY) suite/everything.py $(if $(ENGINE),--engine '$(ENGINE)') $(if $(TURN),--turn '$(TURN)')

score: built ## print the counts, what is new and what is lost since the last commit
	@$(PY) suite/score.py score $(OPTIONS)

accept: ## add what passes in the last run to suite/passed
	@$(PY) suite/score.py accept $(OPTIONS)

compare: built ## name the boxes that differ from Chromium: PAGE=file or address, ENGINE=firefox, ALL=1
	@$(PY) suite/compare.py '$(PAGE)' $(if $(ENGINE),--engine '$(ENGINE)') $(if $(ALL),--all)

# Ruff looks for faults only (E9 and F), whatever settings a person has. In holdout/ it says only the place and the fault, which names the variable or import that it is about, and shows no line, since whoever
# builds a feature may not see those files. Every step runs, also after a red one. The source is not laid out by cargo fmt.
lint: ## clippy, ruff and shellcheck, each finding is an error, and no forbidden dependency
	@for p in ruff shellcheck cargo; do command -v $$p > /dev/null || { echo "$$p is missing, and make lint needs it"; exit 1; }; done
	@cargo clippy --version > /dev/null 2>&1 || { echo "clippy is missing, and make lint needs it"; exit 1; }
	@red=0; $(PYTHON) -I suite/forbidden.py || red=1; \
	ruff check --quiet --isolated --no-cache --select E9,F suite docs/film.py docs/walkthrough/render.py || red=1; \
	ruff check --quiet --isolated --no-cache --select E9,F --output-format concise holdout || red=1; \
	shellcheck suite/*.sh || red=1; \
	cargo clippy --release --all-targets --offline --quiet -- -D warnings || red=1; \
	exit $$red

stop-browsers: ## stop the reference browsers now; they also stop after 20 minutes without use
	@$(PY) suite/reference.py stop

count: ## commits that touch the product, its checks, or records
	@sh suite/count.sh | $(PYTHON) -I suite/look.py table commits

look: ## show the look, and check its colours and that a pipe gets plain text
	@$(PYTHON) -I suite/look.py
	@$(PYTHON) -I suite/look.py check $(PYTHON) -I suite/look.py

pictures: built ## draw the pictures of WALKTHROUGH.md again, or only those with PART=name in their name
	@$(PY) docs/walkthrough/render.py walkthrough $(PART)

film: built ## draw the film of the README and the still of the viewer again
	@$(PY) docs/film.py

clean: ## remove what was built, but not ./tmp with the test data
	@cargo clean --quiet
