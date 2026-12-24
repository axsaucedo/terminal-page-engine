.DEFAULT_GOAL := help
.PHONY: help build lint count look

help: ## list the targets
	@grep -E '^[a-zA-Z_-]+:.*## ' $(MAKEFILE_LIST) | awk -F ':.*## ' '{printf "  %-12s %s\n", $$1, $$2}'

build: ## build the program
	@cargo build --release -j 2

lint: ## fail if a forbidden dependency is used
	@python3 -I suite/forbidden.py

count: ## commits that touch the product, its checks, or records
	@sh suite/count.sh | python3 -I suite/look.py table commits

look: ## show the look, and check its colours and that a pipe gets plain text
	@python3 -I suite/look.py
	@python3 -I suite/look.py check python3 -I suite/look.py
