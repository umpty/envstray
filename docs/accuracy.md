# How accurate it is

Every number here is from a first run: the tool, as it was then, on public repositories that it had never seen, judged by hand in the source before anything was changed. What was wrong was fixed after each round, so running it again on the same repositories says nothing.

## Certain and possible findings

Only a certain finding makes `check` exit with 1. It counts as wrong when its claim does not hold: the variable is defined, it is none, the code goes on without it, or the same function shows another way to do without it. For the possible ones a random sample was judged in four rounds, by the same rule.

| Round | Repositories | Certain | Wrong | Possible | Wrong in the sample |
|---|---|---|---|---|---|
| 6 | 10 | 41 | 34 | 520 | 38 of 60 |
| 7 | 10 | 4 | 2 | 105 | 15 of 60 |
| 8 | 29 | 128 | 121 | 467 | not judged |
| 9 | 30 | 27 | 8 | 353 | not judged |
| 10 | 29 | 38 | 7 | 520 | not judged |
| 11 | 33 | 11 | 4 | 166 | 12 of 60 |
| 12 | 35 | 29 | 19 | 348 | not judged |
| 13 | 48 | 2 | 0 | 350 | 33 of 55 |

The aim is that fewer than one in ten certain findings is wrong. Rounds 6 to 12 missed it. Before round 13 a rule was added: a variable is only missing for certain where the project has an env file that everybody gets, such as `.env.example`, in a directory above the code. Most of what was wrong came from projects without one, which never said what they need. In round 13 both certain findings were right. Two are too few to say that the aim is met. They do show that it now fails a build seldom, and that most of what it finds is only shown as possible.

After round 13 some rules changed, and no round was made since: code that stops where a fallback would be counts as a stop, what a script or one step of a workflow sets gives nothing to the program, and what only scripts use is shown on request. The first two make more findings certain.

Two of the 50 repositories taken for round 13 had been in rounds 3 and 9 under another name. They are left out here, with the 5 findings of theirs that were in the sample. Neither had a certain finding. One repository of round 11 had been in round 9 in the same way.

In rounds 8, 9 and 10 one finding each is a matter of opinion: the variable is set by the platform that the program is made for. They are counted as right.

One misunderstood thing makes many wrong findings at once. In round 6, 29 came from one name: the project had several classes called `Config`, one of them for settings. In round 8, 118 came from one line in which a library is given its defaults. Since round 9 no more than ten variables of one file can be certain through a library, a class or a function of the project.

What is still wrong most often, among the certain ones:

- A function stops without the variable, but the program only calls it when a feature is switched on in another file.
- A platform or a parent process sets the variable in a way that is not in the project.

And among the possible ones:

- A value that goes into another function, which accepts that it is empty.
- A name that a library or a framework reads by itself, under a prefix that is not known here.
- A key in a schema of something else than the environment, such as stored credentials.
- An env file with a name that says nothing, such as `.envs/.production/.django`, which is not read.

In round 13, 3 of the 33 had one cause that is fixed since: `.env.example` was in git although a rule such as `.env*` covers it, and was taken for a private file.

`--ignore` leaves out such a name.

## Before findings were certain or possible

Rounds 1 to 5 were made with a version that reported everything alike and exited with 1 for all of it.

| Round | Repositories | Findings | Wrong | Right |
|---|---|---|---|---|
| 1 | 18 | 199 | 42 | 79% |
| 2 | 12 | 139 | 88 | 37% |
| 3 | 12 | 152 | 82 | 46% |
| 4 | 15 | 132 | 57 | 57% |
| 5 | 16 | 197 | 51 | 74% |

Another reader judged that version on eight more repositories, more strictly, and found 73% of its findings wrong. That is why only what is certain fails now.

## What it misses

A search with regular expressions for the usual ways to read a variable gave 4300 places in round 1 and 5900 in round 5. Each place that the tool had not listed was looked at. Outside tests, comments and generated files it had missed 21 in round 1, of three forms, and 28 in round 5, of which 23 were `cli.EnvVar("KEY")` in Go. Those forms are read now, except for the other five of round 5. What is known to be missing is in [forms.md](forms.md#what-is-not-recognized).

How many certain findings are only shown as possible was not counted. A place counts as certain only when nothing speaks against it, so there are some.

Another reader tried the other direction on seven repositories: code that stops without a new variable was added to each, and `check` exited with 1 in all seven. The same reader found stops that were read as fallbacks, such as `ENV["KEY"] || raise`, and a Compose file with `${KEY:?}` that stayed silent. Both are fixed since.

## Next to another tool

envsonar 0.4.3 is the closest tool. On the 16 repositories of round 5 it ended with an error on 9, which have no example file at the root. On four of the others its findings were judged by the rule of that round:

| | Findings | Wrong |
|---|---|---|
| envsonar | 81 | 61 |
| envstray, first run of that version | 80 | 20 |

The four are bookwyrm, dawarich, firefly-iii and woodpecker. Most of the difference is code that tests a variable in one line and uses it in another.

Both ran in turn, 7 times each after one run to fill the cache, in one container with 4 cores on an Apple M4 Max that had other work to do. Median, fastest and slowest in milliseconds:

| Repository | Files | envstray | envsonar |
|---|---|---|---|
| lago-api | 9,686 | 258 (254 to 259) | 684 (677 to 699) |
| saleor | 4,734 | 443 (437 to 456) | 1180 (1174 to 1207) |
| windmill | 12,168 | 454 (448 to 476) | 3092 (3072 to 3289) |

## The repositories

The rules were made on these 52, whose findings are not counted anywhere: outline/outline, documenso/documenso, t3-oss/create-t3-app, fastapi/full-stack-fastapi-template, getredash/redash, healthchecks/healthchecks, getfider/fider, gotenberg/gotenberg, rust-lang/crates.io, launchbadge/realworld-axum-sqlx, BookStackApp/BookStack, symfony/demo, chatwoot/chatwoot, maybe-finance/maybe, deviantony/docker-elk, getsentry/self-hosted, umami-software/umami, formbricks/formbricks, langgenius/dify, paperless-ngx/paperless-ngx, usememos/memos, gotify/server, svix/svix-webhooks, dani-garcia/vaultwarden, koel/koel, monicahq/monica, roots/bedrock, mastodon/mastodon, feedbin/feedbin, laradock/laradock, docker-mailserver/docker-mailserver, thedevs-network/kutt, apache/answer, polarsource/polar, wagtail/bakerydemo, coollabsio/coolify, pi-hole/docker-pi-hole, rust-lang/docs.rs, forem/forem, antiwork/gumroad, hatchet-dev/hatchet, hoppscotch/hoppscotch, invoiceninja/invoiceninja, LemmyNet/lemmy, lobsters/lobsters, open-webui/open-webui, pixelfed/pixelfed, pocket-id/pocket-id, rust-lang/triagebot, triggerdotdev/trigger.dev, twentyhq/twenty, muety/wakapi.

The rounds, on their main branch of 25 December 2026:

1. Sylius/Sylius, akaunting/akaunting, atuinsh/atuin, mozilla/bedrock, rust-lang/bors, ghostfolio/ghostfolio, huginn/huginn, immich-app/immich, apache/incubator-devlake, linkwarden/linkwarden, mailcow/mailcow-dockerized, mfts/papermark, makeplane/plane, lukevella/rallly, umputun/remark42, rubygems/rubygems.org, snipe/snipe-it, wger-project/wger
2. Forceu/Gokapi, LinkStackOrg/LinkStack, bugsink/bugsink, cachethq/cachet, nextcloud/docker, Dokploy/dokploy, hackclub/hcb, karakeep-app/karakeep, lldap/lldap, mealie-recipes/mealie, miurla/morphic, semaphoreui/semaphore
3. ArchiveBox/ArchiveBox, CapSoftware/Cap, gomods/athens, jitsi/docker-jitsi-meet, freescout-help-desk/freescout, rubyforgood/human-essentials, kellnr/kellnr, openstatusHQ/openstatus, pterodactyl/panel, photoview/photoview, taigaio/taiga-back, usesend/useSend
4. calcom/cal.diy, crowdsecurity/crowdsec, decidim/decidim, filamentphp/demo, evcc-io/evcc, flipt-io/flipt, novuhq/novu, openfoodfoundation/openfoodnetwork, internetarchive/openlibrary, pretix/pretix, quickwit-oss/quickwit, symfony/ux, wagtail/wagtail-localize, pi-hole/web, zulip/zulip-desktop
5. TriliumNext/Trilium, actualbudget/actual, bookwyrm-social/bookwyrm, Freika/dawarich, directus/directus, firefly-iii/firefly-iii, getlago/lago-api, knadh/listmonk, meilisearch/meilisearch, miniflux/v2, nocodb/nocodb, saleor/saleor, shlinkio/shlink, windmill-labs/windmill, woodpecker-ci/woodpecker, zulip/zulip-mobile
6. alphagov/whitehall, argoproj/argo-cd, Budibase/budibase, grafana/oncall, laravelio/laravel.io, n8n-io/n8n, PostHog/posthog, pypi/warehouse, sourcebot-dev/sourcebot, zulip/zulip
7. alphagov/publishing-api, bikeindex/bike_index, cfpb/consumerfinance.gov, freedomofpress/securedrop, Leantime/leantime, mattermost/mattermost, medusajs/medusa, monkeytypegame/monkeytype, openobserve/openobserve, payloadcms/payload
8. alphagov/content-data-api, alphagov/signon, apache/airflow, apache/superset, AppFlowy-IO/AppFlowy-Cloud, baptisteArno/typebot.io, boxyhq/jackson, cloudflare/workers-sdk, codidact/qpixel, DefectDojo/django-DefectDojo, DFE-Digital/apply-for-teacher-training, DFE-Digital/register-trainee-teachers, diaspora/diaspora, exercism/website, grafana/k6, hashicorp/terraform-cdk, Infisical/infisical, keystonejs/keystone, lightdash/lightdash, logto-io/logto, loomio/loomio, mozilla/addons-server, mozilla/kitsune, opf/openproject, reacherhq/check-if-email-exists, requarks/wiki, strapi/strapi, theodinproject/theodinproject, ToolJet/ToolJet
9. alphagov/collections-publisher, alphagov/frontend, ansible/awx, apitable/apitable, appsmithorg/appsmith, catarse/catarse, coder/coder, consuldemocracy/consuldemocracy, crater-invoice/crater, dagger/dagger, denoland/fresh, DFE-Digital/publish-teacher-training, dubinc/dub, elie222/inbox-zero, freeCodeCamp/freeCodeCamp, hcengineering/platform, highlight/highlight, hyperdxio/hyperdx, inngest/inngest, inventree/InvenTree, jumpserver/jumpserver, livekit/livekit, mozilla/pontoon, netbox-community/netbox, openreplay/openreplay, publify/publify, readthedocs/readthedocs.org, RocketChat/Rocket.Chat, solidusio/solidus, svenstaro/miniserve
10. activepieces/activepieces, alphagov/email-alert-api, amplication/amplication, argoproj/argo-workflows, avalonmediasystem/avalon, backstage/backstage, civitai/civitai, DFE-Digital/early-careers-framework, ever-co/ever-gauzy, fatfreecrm/fat_free_crm, growthbook/growthbook, harness/gitness, HumanSignal/label-studio, ietf-tools/datatracker, jitsucom/jitsu, kimai/kimai, mautic/mautic, medplum/medplum, mozilla/sccache, openfga/openfga, otwcode/otwarchive, rubyforgood/casa, searxng/searxng, SigNoz/signoz, supabase/supabase, traefik/traefik, TryGhost/Ghost, Unleash/unleash, vectordotdev/vector
11. alphagov/govuk-chat, alphagov/smart-answers, bigbluebutton/greenlight, boxyhq/saas-starter-kit, coopcycle/coopcycle-web, DFE-Digital/teacher-training-api, documize/community, drakkan/sftpgo, edx/edx-platform, frappe/helpdesk, FreshRSS/FreshRSS, gravitl/netmaker, hackforla/website, hoppscotch/proxyscotch, LemmyNet/lemmy-ui, maplibre/martin, MarketSquare/robotframework-browser, medplum/foomedical, mitodl/ocw-studio, mozilla/bugbug, netbirdio/netbird, nhost/nhost, pocketbase/pocketbase, publiclab/plots2, pupilfirst/pupilfirst, rustdesk/rustdesk-server, shadcn-ui/taxonomy, sharetribe/sharetribe, Shopify/shipit-engine, steven-tey/precedent, usefathom/fathom, vercel/commerce, webrecorder/browsertrix
12. 1Panel-dev/1Panel, alphagov/content-publisher, alphagov/travel-advice-publisher, bagisto/bagisto, casdoor/casdoor, CircuitVerse/CircuitVerse, dagster-io/dagster, dexidp/dex, DFE-Digital/schools-experience, django-oscar/django-oscar, docmost/docmost, evershopcommerce/evershop, feast-dev/feast, Growstuff/growstuff, hotosm/tasking-manager, ixartz/Next-js-Boilerplate, kanboard/kanboard, kobotoolbox/kpi, meltano/meltano, mlflow/mlflow, mozilla/fxa, nocobase/nocobase, openedx/credentials, openwisp/openwisp-controller, ory/kratos, paradedb/paradedb, Part-DB/Part-DB-server, photoprism/photoprism, PrefectHQ/prefect, redwoodjs/redwood, spacedriveapp/spacedrive, teableio/teable, vendure-ecommerce/vendure, wallabag/wallabag, zammad/zammad
13. AnswerOverflow/AnswerOverflow, avo-hq/avo, bullet-train-co/bullet_train, chatwoot/docs, codecov/codecov-api, codecov/worker, cookiecutter/cookiecutter-django, discourse/discourse_docker, dittofeed/dittofeed, epicweb-dev/epic-stack, excalidraw/excalidraw-room, getlago/lago-front, gitroomhq/postiz-app, hackclub/hackatime, hcengineering/huly-selfhost, isomerpages/isomercms-backend, langwatch/langwatch, laravel/forge-sdk, lightdash/lightdash-docs, mickasmt/next-saas-stripe-starter, midday-ai/midday, nextauthjs/next-auth-example, nextjs/saas-starter, opengovsg/FormSG, openpanel-dev/openpanel, openstax/tutor-server, openstreetmap/openstreetmap-website, pinkary-project/pinkary.com, postalserver/postal, pretalx/pretalx, pythonitalia/pycon, remix-run/indie-stack, requestly/requestly, rowyio/rowy, saasfly/saasfly, sadmann7/skateshop, shadcn-ui/ui, steven-tey/novel, theforeman/foreman, tiagosiebler/binance, tldraw/tldraw, triggerdotdev/examples, tryabby/abby, trycompai/comp, typehero/typehero, usemarble/marble, wasp-lang/open-saas, withastro/astro
