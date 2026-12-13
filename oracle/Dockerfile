# The PHP oracle: the PHP version recorded vectors and parity manifests come
# from. Recording and comparison only; never deployed.
FROM php:8.4.27-cli-bookworm

RUN apt-get update \
    && apt-get install -y --no-install-recommends libicu-dev \
    && docker-php-ext-install intl \
    && rm -rf /var/lib/apt/lists/*

# /work is this repository (read-only); recorders load the packages from
# /work/upstream/<package> (scripts/fetch-upstream.sh).
WORKDIR /work
ENTRYPOINT ["php", "-d", "display_errors=stderr"]
