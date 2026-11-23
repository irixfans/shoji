# Naming collisions: Windows-side repo candidates

Checked 2026-11-22. Collisions only; this does not rank the names.

Registry checks: GitHub = `https://github.com/<name>` returns a page (user or org exists), not redirected. PyPI = JSON API `https://pypi.org/pypi/<name>/json` (the HTML page returns a bot challenge, so it was not used). crates.io = `https://crates.io/api/v1/crates/<name>`. A bogus control name returned 404 on all three. A GitHub account existing says nothing about its contents.

## Summary

| Name | Rating | Main collision |
|---|---|---|
| windigo | significant | rodrigocfd/windigo, Win32 API and GUI library in Go (~645 stars), in the Windows programming space |
| shoji | significant | FLX-2/shoji AI coding desktop app (new, v0.1); crate `shoji` ~10k downloads; PyPI `shoji` (EMBL bioinformatics) |
| ukiyo | minor | Crate `ukiyo` is a 0.0.0 name-reservation placeholder; several small unrelated GitHub projects |
| winfinity | significant | Winfinity live-casino software provider (WSoft Ltd, licensed, 26+ titles); Windows window-manager repo hungsu/Winfinity |
| windy | severe | windy.com weather map (windycom, ~914 stars); crate `windy` (Windows strings library, ~12k downloads); Windows env-var GUI `zeljko-m-gavrilovic/windy`; Nim `treeform/windy` windowing lib |
| winventor | minor | No product found. GitHub account exists (contents unknown); no crate or PyPI package |
| ntrigue | significant | Exact folder `ntrigue` in tenox7/ntgames (Windows NT RISC games repo), i.e. the Windows NT retro niche |
| ntrance | minor | No exact software hit. GitHub account exists (contents unknown). NTrace/NextTrace network tool is near-spelling only |
| ntropy | significant | jakobwesthoff/ntropy Rust Markdown CLI (crate 2.14.1, 554 downloads, active releases); Ntropy fintech SDK (ntropy-network/ntropy-sdk) |
| detente | significant | PyPI `detente` (coding-agent traffic control, 0.1.0); several "Detent" agent orchestrator repos (Go, Node) |
| octant | significant | vmware-archive/octant, Kubernetes dashboard (archived Jan 2023, Apache-2.0); golemfoundation/octant (crypto); crate `octant` and PyPI `octant` (unrelated science tools) |
| ntergalactic | significant | Semrush "Intergalactic" design system (`@semcore/ui`); "Intergalactic" games and consultancies. Name as given (no exact hit) |
| windo2 | minor | IDEC WindO/I-NV2 (HMI touchscreen software); Wind2 Software Inc (project-based business software). No exact hit |

## Per name

### windigo
1. Software: [rodrigocfd/windigo](https://github.com/rodrigocfd/windigo), Windows API and GUI in idiomatic Go, ~645 stars (from search snippet). Windows-related. Fork [flozano/windigo](https://github.com/flozano/windigo). Also [marzeq/windigo](https://github.com/marzeq/windigo), Linux fan-control daemon.
2. Products: none notable beyond the above.
3. GitHub: `windigo` exists (200).
4. PyPI: `windigo` not found. crates.io: not found.
5. Meaning: "wendigo" is a monster from Algonquian folklore. "Windigo" is a spelling variant, so using it for a product may read as a loose reference to that tradition. Worth a check.
6. Rating: **significant**. Same Windows-programming space as the repo.

### shoji
1. Software: [FLX-2/shoji](https://github.com/FLX-2/shoji), desktop app that plans and checks code changes with AI models (Shoji 0.1, recent). [EMBL-Hentze-group/Shoji](https://github.com/EMBL-Hentze-group/Shoji), eCLIP/iCLIP toolkit. [richardanaya/shoji](https://github.com/richardanaya/shoji), Rust VBox/HBox layout. [yyyaaan/shoji](https://github.com/yyyaaan/shoji), macOS terminal host. [Taheri-meisam/shoji](https://github.com/Taheri-meisam/shoji), Windows/Linux second-screen dashboard.
2. Products: none.
3. GitHub: `shoji` exists (200).
4. PyPI: `shoji` exists, v0.47.0, bioinformatics ("Replacement for htseq-clip"). crates.io: `shoji` exists, v0.1.0, "A vbox/hbox layout system", ~10,426 downloads.
5. Meaning: "shoji" is the Japanese sliding paper screen. No slang.
6. Rating: **significant**. A crate with ~10k downloads and an AI coding app share the name. Both are within software development.

### ukiyo
1. Software: [Obed0101/ukiyo](https://github.com/Obed0101/ukiyo), C# game engine (pre-alpha). [SuplenC/ukiyo](https://github.com/SuplenC/ukiyo), Wayland live wallpapers (Rust, wgpu). [GopkoDev/ukiyo](https://github.com/GopkoDev/ukiyo), image-generation workbench. [wynlo/ukiyo](https://github.com/wynlo/ukiyo), sprite atlas CLI. [leopardslab/ukiyo](https://github.com/leopardslab/ukiyo), container update tool.
2. Products: none notable.
3. GitHub: `ukiyo` exists (200).
4. PyPI: `ukiyo` not found (JSON 404). crates.io: `ukiyo` exists, but as v0.0.0, "Name reservation release", ~27 downloads.
5. Meaning: "ukiyo" is the Buddhist "floating world" / "sorrowful world" term, also the root of ukiyo-e prints. Cultural association, not slang.
6. Rating: **minor**. Several small projects; the crate is only a placeholder.

### winfinity
1. Software: [hungsu/Winfinity](https://github.com/hungsu/Winfinity), Windows window manager (infinite horizontal workspace, small project).
2. Products: **Winfinity live casino** (winfinity.live), WSoft Ltd, Riga, Latvia, licensed by the Latvian IAUI; 26+ titles; SiGMA Best Live Platform Provider 2025 (per the company, via search snippet). Also win-finity.com, an AI enterprise software and engineering firm. A Google Play quiz app "Winfinity" by Firerio.
3. GitHub: `winfinity` exists (200).
4. PyPI: `winfinity` not found (JSON 404). crates.io: not found.
5. Meaning: "Win" plus casino-style branding. Unfortunate association for a product name on the gambling side.
6. Rating: **significant**. The best-known Winfinity is a commercial gaming-software company; a trademark or search clash is likely. The window-manager repo is in the Windows space.

### windy
1. Software: [windycom](https://github.com/windycom), Windy.com weather map API and Leaflet plugin (~914 stars, from search snippet). [treeform/windy](https://github.com/treeform/windy), Nim windowing library using native OS APIs (~139 stars). [zeljko-m-gavrilovic/windy](http://github.com/zeljko-m-gavrilovic/windy), Windows GUI for user and system environment variables (PyPI `windy` 0.9.9). [takubokudori/windy](https://github.com/takubokudori/windy), Windows strings library (crate `windy` 0.4.0, ~12,125 downloads). [webeetle/windy](https://github.com/webeetle/windy), React UI kit (~142 stars). Also [techyminati/windy](https://github.com/techyminati/windy) (Flutter weather app).
2. Products: Windy.com, a widely used weather-map service.
3. GitHub: `windy` exists (200).
4. PyPI: `windy` exists (0.9.9, the Windows env-var GUI). crates.io: `windy` exists (0.4.0, Windows strings library, ~12k downloads).
5. Meaning: plain English word. No slang noted.
6. Rating: **severe**. Windy.com is a well-known product, and the crate and PyPI package are Windows-related software with real download counts. Keyword searches for "windy" will mostly return other projects.

### winventor
1. Software: none found for the exact name.
2. Products: no exact hit. Search returned Autodesk Inventor (CAD), Winmostar (molecular modelling), Winaero, WinPenPack, Installer VISE. These are near-spelling matches only.
3. GitHub: `winventor` exists (200). Contents unknown; not checked further.
4. PyPI: not found (JSON 404). crates.io: not found.
5. Meaning: "Inventor" is also the name of Autodesk's CAD product; a sound-alike.
6. Rating: **minor**. Nothing in software searches; the GitHub account is the only hit, and its owner is unknown. Search coverage of small projects is partial, so this is not a full clearance.

### ntrigue
1. Software: [tenox7/ntgames](https://github.com/tenox7/ntgames), games for Windows NT, mostly RISC, with a folder named `ntrigue` (search snippet did not describe it; contents not opened). No other exact software hit.
2. Products: none found. "Intrigue" hits (Intrigue Core security framework, Intrigue app, Honor & Intrigue RPG) are misspelling-adjacent only.
3. GitHub: `ntrigue` not found (404).
4. PyPI: `ntrigue` not found (JSON 404). crates.io: not found.
5. Meaning: a misspelling of "intrigue".
6. Rating: **significant**. The exact name sits inside a Windows NT retro repo, the same niche as the planned work. Stars for tenox7/ntgames not checked (unsure).

### ntrance
1. Software: no exact hit. [nxtrace/NTrace-core](https://github.com/nxtrace/NTrace-core) (NextTrace, Go traceroute tool) and [nxtrace/NTrace-dev](https://github.com/nxtrace/NTrace-dev) are spelling-adjacent only.
2. Products: none found.
3. GitHub: `ntrance` exists (200). Contents unknown; not checked.
4. PyPI: `ntrance` not found (JSON 404). crates.io: not found.
5. Meaning: "entrance", and "trance" (electronic music genre). Possibly read as a misspelling.
6. Rating: **minor**. No software hit; the GitHub account only.

### ntropy
1. Software: [jakobwesthoff/ntropy](https://github.com/jakobwesthoff/ntropy), Rust Markdown note-taking CLI, active releases (v2.13.0 on 17 Nov, per search snippet; crate v2.14.1, 554 downloads). [ntropy-network/ntropy-sdk](https://github.com/ntropy-network/ntropy-sdk), Python SDK for the Ntropy API. [londoed/ntropy](https://github.com/londoed/ntropy), neural network in Crystal. [daneroo/node-ntropy](https://github.com/daneroo/node-ntropy), entropy coding module.
2. Products: **Ntropy**, a fintech company (transaction enrichment API, per its SDK and a third-party profile).
3. GitHub: `ntropy` exists (200), owner not checked.
4. PyPI: `ntropy` not found (JSON 404). crates.io: `ntropy` exists (v2.14.1, 554 downloads).
5. Meaning: a near-misspelling of "entropy". It will be mistyped in search and search results will mix in the other "entropy" tools.
6. Rating: **significant**. An active crate and a fintech company with an SDK both use the name.

### detente
1. Software: [laypatel13/detente](https://github.com/laypatel13/detente) (PyPI `detente` 0.1.0, "Traffic control for coding agents"). Several "Detent" repos (exact spelling differs): [digitaldrywood/detent](https://github.com/digitaldrywood/detent), Go agent orchestrator (FSL-1.1-ALv2; forks michaelhvisser/detent and themaksat/detent). [jay23606/detent](https://github.com/jay23606/detent), Claude Code plan runner (Node, MIT). [ysilvestrov/detent](https://github.com/ysilvestrov/detent), AI-agent skills and tools. Also [bjarneo/detent](https://github.com/bjarneo/detent) (Android home screen), [alexmorrison12/detent](https://github.com/alexmorrison12/detent) (concept site).
2. Products: none noted. Detente is also a diplomatic term (Cold War relaxation of tension).
3. GitHub: `detente` exists (200), owner not checked.
4. PyPI: `detente` exists (0.1.0, coding-agent tool). crates.io: not found.
5. Meaning: standard word ("easing of tensions"). No slang.
6. Rating: **significant**. An exact PyPI package in the AI coding-agent tooling space, which has many "Detent"-named projects close by.

### octant
1. Software: [vmware-archive/octant](https://github.com/vmware-archive/octant), Kubernetes developer dashboard, Apache-2.0, archived 19 Jan 2023 (stars not captured; unsure). [golemfoundation/octant](https://github.com/golemfoundation/octant), public-goods funding platform (GPL-3.0). [Ogard-Labs/octant](https://github.com/Ogard-Labs/octant), macOS AI workspace (technical preview). [reynoldsme/octant](https://github.com/reynoldsme/octant), Go terminal image renderer. [lazarusA/octant](https://github.com/lazarusA/octant), Rust N-dimensional dataset viewer.
2. Products: Octant (Kubernetes) from VMware (archived). Octant (Golem), a Web3 project.
3. GitHub: `octant` exists (200), owner not checked.
4. PyPI: `octant` exists (0.0.13, Objective Cyclone Tracking ANalysis Tools). crates.io: `octant` exists (0.5.1, 296 downloads).
5. Meaning: "octant" is a geometry term (one-eighth of a sphere). No slang.
6. Rating: **significant**. The VMware Kubernetes tool is a well-known project, but archived and not in the Windows space. Crate and PyPI names are taken by unrelated tools.

### ntergalactic
1. Software: no exact hit for "ntergalactic". Searches normalised to "intergalactic": [ObjectJosh/Intergalactic](https://github.com/ObjectJosh/Intergalactic) (Java spaceship game), [Xapollon430/intergalactic](https://github.com/Xapollon430/intergalactic) (design system), SourceForge "intergalactic" FPS project (last updated 2013).
2. Products: **Semrush Intergalactic** design system (`@semcore/ui`, React, 56+ components). Intergalactic Media (software consultancy). Intergalactic Robots (app studio). Intergallactic (UAE tech consultancy, different spelling). Apollo Software "Intergalactic" Android game.
3. GitHub: `ntergalactic` not found (404). The `Intergalactic` org exists (not checked in detail).
4. PyPI: `ntergalactic` not found (JSON 404). crates.io: not found.
5. Meaning: a dropped-letter misspelling of "intergalactic".
6. Rating: **significant**. Semrush's design system is a known software product, though in front-end UI, not the same space. Intergalactic is a common word for many products.

### windo2
1. Software: no exact hit. [Wind2 Software](https://www.bloomberg.com/profile/company/631579Z:US) is a business software company (Fort Collins, CO).
2. Products: **IDEC WindO/I-NV2**, HMI touchscreen programming software (IDEC). Wind2 Software Inc (FMS, Award).
3. GitHub: `windo2` not found (404).
4. PyPI: `windo2` not found (JSON 404). crates.io: not found.
5. Meaning: "WindO" is a product name with the same trademark-like feel as "Windows". "Windo2" sounds like a Windows variant, a possible trademark concern.
6. Rating: **minor**. Industrial HMI and business software, not in the emulator or retro space.

## Notes
- Star counts come from search snippets and are rough. Unsure where not stated.
- Stars for octant (archived VMware repo) and tenox7/ntgames were not captured.
- Trademark checks (USPTO, EUIPO) were not run. Ratings are from web search and registry checks only.
- Search coverage of small GitHub projects is partial. "Clear" ratings are not clearances.

Date checked: 2026-11-22

## Round 2: paper and window names (2026-11-22)

Collisions only; this does not rank the names. Same method as round 1. GitHub = HTTP 200 on `github.com/<name>`, which means a user or org account exists. Every name below returned 200, so none is free on GitHub. PyPI and crates.io were checked through their JSON endpoints. Searches were web searches, not trademark databases (USPTO and EUIPO were not run). Stars come from search snippets or page fetches and are rough.

`shoji` was not re-checked for a new rating. The registry results match round 1 (GitHub, PyPI and crates.io all exist), so it keeps the round 1 rating of significant.

| Name | Rating | Main collision | GitHub name free? |
|---|---|---|---|
| yukimi | minor | bitemyapp/yukimi (NixOS GTK app); allianz/yukimi (enterprise Snowflake tool); no Windows or emulation hit | no (account exists) |
| tsukimi | moderate | tsukinaha/tsukimi, Linux Jellyfin client, ~3.1k stars, in nixpkgs and Flathub | no |
| akari | moderate | crate `akari` (~20k downloads); PyPI `akari` (anime artwork tool); JAXA's AKARI infrared satellite | no |
| chiyogami | minor | Two small projects: a self-hosted pastebin (~80 stars) and a Paper-fork Minecraft server (~104 stars) | no |
| furoshiki | minor | sommepo/furoshiki, Windows and Android game launcher with built-in emulators (7 stars); PyPI `furoshiki` AI companion | no |
| kamishibai | minor | Small projects; reearth/kamishibai npm package; orikami-dev/KamiShibai Android app | no |
| orikata | moderate | Orikata Bio PBC, a Y Combinator company, with the Hikoboshi bioinformatics suite on GitHub | no |
| wagasa | minor | No exact software hit; near-miss names only (wagasi, wagyu, wasa) | no |
| andon | moderate | Andon Labs, an AI evaluation company; andon-ai (PyPI SDK); andon-client (PyPI and npm); mitaku/andon | no |
| noshi | minor | cundd/noshi "The no shi! CMS" (PHP, 18 stars); noshi91/Library (39 stars) | no |

## Per name

### yukimi
1. Software: [bitemyapp/yukimi](https://github.com/bitemyapp/yukimi), NixOS package manager GUI (Rust, GTK 4). [allianz/yukimi](https://github.com/allianz/yukimi), Snowflake provisioning platform (3 stars). [yukino-org/yukimi](https://github.com/yukino-org/yukimi), anime CLI, archived June 2023.
2. Products: none notable.
3. GitHub: exists (200).
4. PyPI: 404. crates.io: 404.
5. Meaning: "yukimi" is a Japanese term for viewing snow. No slang.
6. Rating: **minor**. Only small or unrelated projects; nothing in Windows, emulation or retro computing.

### tsukimi
1. Software: [tsukinaha/tsukimi](https://github.com/tsukinaha/tsukimi), simple third-party Jellyfin client for Linux (GTK4, GPL-3.0, ~3.1k stars per search snippet). Packaged in Flathub, AUR and nixpkgs. Several forks. [salmanbappi/Tsukimi](https://github.com/salmanbappi/Tsukimi), Android manga reader.
2. Products: none beyond the above.
3. GitHub: exists (200).
4. PyPI: 404. crates.io: 404.
5. Meaning: "tsukimi" is moon-viewing. No slang.
6. Rating: **moderate**. A popular project (~3.1k stars) in media playback, outside our space. Not Windows or emulation.

### akari
1. Software: [Field-of-Dreams-Studio/akari](https://github.com/Field-of-Dreams-Studio/akari), crate `akari` 0.2.8, "Dynamic & Weakly Typed Programming Powered by Rust", ~20,097 downloads. [mananapr/akari](https://github.com/mananapr/akari), PyPI `akari` 0.6, anime artwork manager. [AkariGroup/akari_software](https://github.com/AkariGroup/akari_software), base software for the AKARI robot (51 repos in the org). [Cutano/ProjectAkari](https://github.com/Cutano/ProjectAkari), DirectX 12 toy renderer for Windows 10 and 11 (small). [Borroot/akari](https://github.com/Borroot/akari), Light Up puzzle solver.
2. Products: JAXA's AKARI infrared satellite (2006 to 2011, a well-known space mission). Not software, but it is a famous trademark-like name in astronomy.
3. GitHub: exists (200).
4. PyPI: exists (`akari` 0.6). crates.io: exists (`akari` 0.2.8, ~20k downloads).
5. Meaning: Japanese for "light" or "lantern" (and a common given name). No slang.
6. Rating: **moderate**. A crate with ~20k downloads and a famous JAXA mission, both outside our space. Nothing in Windows, emulation or retro computing above small scale.

### chiyogami
1. Software: [rhee876527/chiyogami](https://github.com/rhee876527/chiyogami), self-hosted pastebin in Go (~80 stars, BSD-3-Clause, latest v1.5.6). [bea4dev/Chiyogami](https://github.com/bea4dev/Chiyogami), Minecraft server, a Paper fork (~104 stars). [akabane-meifai/chiyogami](https://github.com/akabane-meifai/chiyogami), small repo with no description.
2. Products: none notable.
3. GitHub: exists (200).
4. PyPI: 404. crates.io: 404.
5. Meaning: "chiyogami" is a Japanese patterned origami paper. No slang.
6. Rating: **minor**. Two projects with about 100 stars each, in unrelated spaces (pastebin, Minecraft). Not popular enough for moderate.

### furoshiki
1. Software: [sommepo/furoshiki](https://github.com/sommepo/furoshiki), game launcher for Windows and Android with built-in emulators, text hooking and sentence mining (GPL-3.0, 7 stars, 0 forks, latest 0.3.2, no release date shown). This is the closest overlap with our space, but it is small. [colinnoah/Furoshiki](https://github.com/colinnoah/Furoshiki), macOS menu bar toolkit (star count not captured). [motemen/furoshiki2](https://github.com/motemen/furoshiki2), command-line tool. [ukaji3/furoshiki](https://github.com/ukaji3/furoshiki), Go CLI that bundles a website into one HTML file.
2. Products: none found.
3. GitHub: exists (200).
4. PyPI: `furoshiki` exists (0.1.12, "Self-aware AI companion system"). crates.io: 404.
5. Meaning: a Japanese cloth for wrapping objects. No slang.
6. Rating: **minor**. The game launcher overlaps with emulation but has 7 stars. Everything else is small or unrelated. Unsure whether colinnoah/Furoshiki is larger, since its stars were not captured.

### kamishibai
1. Software: [nuitsjp/KAMISHIBAI](https://github.com/nuitsjp/KAMISHIBAI), WPF navigation library. [reearth/kamishibai](https://github.com/reearth/kamishibai), npm package that turns a web page into a video (Re:Earth project). [orikami-dev/KamiShibai](https://github.com/orikami-dev/kamishibai), Android ad-free YouTube client built on SmartTube. [Matzo/Kamishibai](https://github.com/Matzo/Kamishibai), iOS tutorial library. [TLOGBen/kamishibai](https://awesomeclaudeplugins.com/TLOGBen/kamishibai), Claude Code plugin.
2. Products: none notable. The name is also a Japanese art form.
3. GitHub: exists (200).
4. PyPI: 404. crates.io: 404.
5. Meaning: "picture-story show", a traditional form. No slang.
6. Rating: **minor**. Several small projects in mobile, web and WPF. Nothing in Windows emulation or retro computing.

### orikata
1. Software: [orikata-bio/hikoboshi](https://github.com/orikata-bio/hikoboshi), native protein alignment runtime (C++ core, Python API, Apache-2.0, pre-1.0). [Terence-Wong/orikata](https://github.com/Terence-Wong/orikata), origami FOLD animation site (unlicensed). The second hit is in the origami space, so it is close to the Origami name.
2. Products: **Orikata Bio PBC**, a Y Combinator company (brands: Orikata Bio and Megure Labs), per [its YC profile](https://www.ycombinator.com/companies/orikata-bio-pbc) and [orikata.bio/hikoboshi](https://orikata.bio/hikoboshi/).
3. GitHub: exists (200).
4. PyPI: 404. crates.io: 404.
5. Meaning: Japanese surname-like word. No slang.
6. Rating: **moderate**. A funded company with a real software product, outside our space.

### wagasa
1. Software: no exact hit. Near misses only: [kinokinokoko/wagasi](https://github.com/kinokinokoko/wagasi) (one HTML file), [mapbox/wagyu](https://github.com/mapbox/wagyu), [mazzegi/wasa](https://github.com/mazzegi/wasa).
2. Products: none found.
3. GitHub: exists (200). Contents not checked.
4. PyPI: 404. crates.io: 404.
5. Meaning: Japanese paper umbrella. No slang.
6. Rating: **minor**. Only the GitHub account exists, so this is not a clear result. Search coverage of small projects is partial.

### andon
1. Software: [andonhq/andon](https://github.com/andonhq/andon) (SDK behind PyPI `andon-ai` 0.8.3, workflows CLI). [mitaku/andon](https://github.com/mitaku/andon), one-person software factory where AI agents work from a ledger (Go). [PrimeFoldTools/Andon](https://github.com/PrimeFoldTools/andon), quality system for AI-assisted work. [stonecharioteer/andon](https://github.com/stonecharioteer/andon), signal-light notifier (Python and Arduino). `andon-client` on PyPI 1.0.0 and npm `@smartrsolutions/andon-client`, for an iOS dashboard app. Exact name `andon` is not on PyPI (404) or crates.io (404).
2. Products: **Andon Labs**, an AI safety company that evaluates agents and runs real stores (Vending-Bench). Y Combinator W24 per [ai.engineer profile](https://ai.engineer/orgs/andon-labs) and [IEEE Spectrum](https://spectrum.ieee.org/andon-labs-agentic-ai-businesses). Andon App for iOS and Android (github.com/andonapp).
3. GitHub: exists (200).
4. PyPI: `andon` 404 (related packages `andon-ai` and `andon-client` exist). crates.io: 404.
5. Meaning: a Toyota production term for the cord or signal that stops the line. Some users will read it as a manufacturing or quality term, which may fit or may not.
6. Rating: **moderate**. A real AI company and several packages use the name, all outside our space.

### noshi
1. Software: [cundd/noshi](https://github.com/cundd/noshi), "The no shi! CMS" (PHP, MIT, 18 stars). [AnasAlsmele/Noshi](https://github.com/AnasAlsmele/Noshi), front-end toolkit (0 stars). [noshi91/Library](https://github.com/noshi91/Library), competitive-programming snippets (39 stars). [uuhai0625/noshi-maker](https://github.com/uuhai0625/noshi-maker), browser tool for noshi paper.
2. Products: none.
3. GitHub: exists (200).
4. PyPI: 404. crates.io: 404.
5. Unfortunate reading: "noshi" sounds like "no shi". The CMS's own tagline is "The no shi! CMS", so the pun is already in use. Noshi is also a Japanese gift-wrap paper.
6. Rating: **minor**. Small projects only, all unrelated.
