.DEFAULT_GOAL := help
.PHONY: help lint count

help: ## list the targets
	@grep -E '^[a-zA-Z_-]+:.*## ' $(MAKEFILE_LIST) | awk -F ':.*## ' '{printf "  %-12s %s\n", $$1, $$2}'

lint: ## fail if a forbidden dependency is used
	@python3 -I suite/forbidden.py

count: ## commits that touch the product, its checks, or records
	@sh suite/count.sh
