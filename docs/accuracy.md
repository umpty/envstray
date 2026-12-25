# How accurate it is

The rules were made on 52 public repositories. Then the tool ran on 73 others in five rounds. Every finding of a first run was looked up in the source and judged by hand, before anything was changed. The causes of the wrong ones were fixed after each round, so only a first run says something about a project the tool has never seen.

| Round | Repositories | Findings | Wrong | Right |
|---|---|---|---|---|
| 1 | 18 | 199 | 42 | 79% |
| 2 | 12 | 139 | 88 | 37% |
| 3 | 12 | 152 | 82 | 46% |
| 4 | 15 | 132 | 57 | 57% |
| 5 | 16 | 197 | 51 | 74% |

A finding counts as wrong when its claim does not hold, and also when the code reads a variable as if it were needed but a function further on works without it. In round 5 that second kind was about two thirds. One pattern in one repository can make many wrong findings: 45 of those in round 2 came from one function for defaults, and 62 of those in round 3 from one project.

After the fixes the same repositories give 159, 52, 81, 95 and 183 findings.

## What is still wrong most often

- A value that goes into another function, which accepts that it is empty: `withProfile(process.env.BENCH_PROFILE, ...)`.
- A variable that a hosting platform or a store for apps provides under a common name, such as `BRANCH`.
- An entry of an example file that only a container image from another repository reads.
- A default argument of a method: `def enabled?(value: ENV["KEY"])`.

`--ignore` leaves out such a name.

## What it misses

A search with regular expressions for the usual ways to read a variable gave 4300 places in round 1 and 5900 in round 5. Each place that the tool had not listed was looked at. Outside tests, comments and generated files it had missed 21 in round 1, of three forms, and 28 in round 5, of which 23 were `cli.EnvVar("KEY")` in Go. Those forms are read now, except for the other five of round 5. What is known to be missing is in [forms.md](forms.md#what-is-not-recognized).

## Next to another tool

envsonar 0.4.3 is the closest tool. On the 16 repositories of round 5 it ended with an error on 9, which have no example file at the root. On four of the others its findings were judged by the same rule:

| | Findings | Wrong |
|---|---|---|
| envsonar | 81 | 61 |
| envstray, first run | 80 | 20 |

The four are bookwyrm, dawarich, firefly-iii and woodpecker. Most of the difference is code that tests a variable in one line and uses it in another.

Both ran in turn, 7 times each after one run to fill the cache, in one container with 4 cores on an Apple M4 Max that had other work to do. Median, fastest and slowest in milliseconds:

| Repository | Files | envstray | envsonar |
|---|---|---|---|
| lago-api | 9,686 | 198 (181 to 201) | 704 (669 to 739) |
| saleor | 4,734 | 133 (126 to 148) | 1212 (1152 to 1235) |
| windmill | 12,165 | 355 (336 to 372) | 2994 (2971 to 3082) |

## The repositories

1. Sylius/Sylius, akaunting/akaunting, atuinsh/atuin, mozilla/bedrock, rust-lang/bors, ghostfolio/ghostfolio, huginn/huginn, immich-app/immich, apache/incubator-devlake, linkwarden/linkwarden, mailcow/mailcow-dockerized, mfts/papermark, makeplane/plane, lukevella/rallly, umputun/remark42, rubygems/rubygems.org, snipe/snipe-it, wger-project/wger
2. Forceu/Gokapi, LinkStackOrg/LinkStack, bugsink/bugsink, cachethq/cachet, nextcloud/docker, Dokploy/dokploy, hackclub/hcb, karakeep-app/karakeep, lldap/lldap, mealie-recipes/mealie, miurla/morphic, semaphoreui/semaphore
3. ArchiveBox/ArchiveBox, CapSoftware/Cap, gomods/athens, jitsi/docker-jitsi-meet, freescout-help-desk/freescout, rubyforgood/human-essentials, kellnr/kellnr, openstatusHQ/openstatus, pterodactyl/panel, photoview/photoview, taigaio/taiga-back, usesend/useSend
4. calcom/cal.diy, crowdsecurity/crowdsec, decidim/decidim, filamentphp/demo, evcc-io/evcc, flipt-io/flipt, novuhq/novu, openfoodfoundation/openfoodnetwork, internetarchive/openlibrary, pretix/pretix, quickwit-oss/quickwit, symfony/ux, wagtail/wagtail-localize, pi-hole/web, zulip/zulip-desktop
5. TriliumNext/Trilium, actualbudget/actual, bookwyrm-social/bookwyrm, Freika/dawarich, directus/directus, firefly-iii/firefly-iii, getlago/lago-api, knadh/listmonk, meilisearch/meilisearch, miniflux/v2, nocodb/nocodb, saleor/saleor, shlinkio/shlink, windmill-labs/windmill, woodpecker-ci/woodpecker, zulip/zulip-mobile
