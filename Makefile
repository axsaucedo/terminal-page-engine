.DEFAULT_GOAL := help
.PHONY: help setup build test score accept compare lint count look stop-browsers

# Every worktree shares the Python and the test data in the main checkout.
MAIN := $(shell dirname "$$(git rev-parse --path-format=absolute --git-common-dir)")
PY := $(MAIN)/tmp/venv/bin/python
OPTIONS = $(if $(ENGINE),--engine '$(ENGINE)') $(if $(SETS),--sets $(SETS)) $(if $(DATA),--data $(DATA)) $(if $(PASSED),--passed $(PASSED)) $(if $(RESULTS),--results $(RESULTS)) $(if $(ALL),--all)

help: ## list the targets
	@grep -E '^[a-zA-Z_-]+:.*## ' $(MAKEFILE_LIST) | awk -F ':.*## ' '{printf "  %-12s %s\n", $$1, $$2}'

setup: $(PY) ## make the Python and the test data if they are missing (LISTS=dir OUT=dir for other lists)
	@$(PY) suite/setup.py $(if $(LISTS),--lists $(LISTS)) $(if $(OUT),--out $(OUT))

$(PY):
	python3 -m venv $(MAIN)/tmp/venv
	$(PY) -m pip install --quiet playwright==1.65.2 pillow==13.0.0 || { rm -rf $(MAIN)/tmp/venv; echo "the Python packages could not be installed, so there is no tmp/venv"; exit 1; }
	$(PY) -m playwright install chromium firefox

build: ## build the program
	@cargo build --release -j 1

test: ## run every check, or only SETS=tokens,tree,url,layout,pages,style,text,boxes,pictures
	@$(PY) suite/score.py test $(OPTIONS)

score: ## print the counts, what is new and what is lost since the last commit
	@$(PY) suite/score.py score $(OPTIONS)

accept: ## add what passes in the last run to suite/passed
	@$(PY) suite/score.py accept $(OPTIONS)

compare: ## name the boxes that differ from Chromium: PAGE=file or address, ENGINE=firefox, ALL=1
	@$(PY) suite/compare.py '$(PAGE)' $(if $(ENGINE),--engine '$(ENGINE)') $(if $(ALL),--all)

lint: ## fail if a forbidden dependency is used
	@python3 -I suite/forbidden.py

stop-browsers: ## stop the reference browsers now; they also stop after 20 minutes without use
	@$(PY) suite/reference.py stop

count: ## commits that touch the product, its checks, or records
	@sh suite/count.sh | python3 -I suite/look.py table commits

look: ## show the look, and check its colours and that a pipe gets plain text
	@python3 -I suite/look.py
	@python3 -I suite/look.py check python3 -I suite/look.py