{
  description = "Abrufen — high-cohesion YAML-to-Anki compiler, linter, and sync CLI (Schema v1)";

  inputs = {
    # Rolling unstable channel for Rust 2024 (1.85+) toolchains and current Cargo tooling.
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    flake-parts.url = "github:hercules-ci/flake-parts";
    systems.url = "github:nix-systems/default";

    advisory-db = {
      url = "github:rustsec/advisory-db";
      flake = false;
    };

    crane.url = "github:ipetkov/crane";

    devshell = {
      url = "github:numtide/devshell";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    treefmt-nix = {
      url = "github:numtide/treefmt-nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      flake-parts,
      systems,
      ...
    }@inputs:
    flake-parts.lib.mkFlake { inherit inputs; } {
      systems = import systems;

      imports = [
        inputs.devshell.flakeModule
        inputs.treefmt-nix.flakeModule
      ];

      perSystem =
        {
          pkgs,
          system,
          ...
        }:
        let
          inherit (pkgs) lib stdenv;

          # Single pinned Rust toolchain constant threaded through crane, treefmt, and devshell.
          # Once rust-toolchain.toml is added, switch to `pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml`.
          rustBase = pkgs.rust-bin.stable.latest.default;

          ciRustToolchain = rustBase.override {
            extensions = [
              "clippy"
              "rustfmt"
            ];
          };

          devRustToolchain = rustBase.override {
            extensions = [
              "clippy"
              "rust-analyzer"
              "rust-src"
              "rustfmt"
            ];
          };

          # Use mold on Linux for fast linking without breaking Darwin (Mach-O) or clobbering RUSTFLAGS.
          moldStdenv =
            p: if p.stdenv.hostPlatform.isLinux then p.stdenvAdapters.useMoldLinker p.stdenv else p.stdenv;

          moldCc = (moldStdenv pkgs).cc;

          craneLib = ((inputs.crane.mkLib pkgs).overrideToolchain ciRustToolchain).overrideScope (
            _final: _prev: {
              stdenvSelector = moldStdenv;
            }
          );

          # Gate Cargo builds gracefully while the repository is in the specification phase.
          hasCargoWorkspace = builtins.pathExists ./Cargo.toml;

          # Keep Cargo sources plus embedded schema, templates, and fixture files.
          schemaOrTemplateFilter =
            path: _type:
            (builtins.match ".*schemas/.*\\.json$" path != null)
            || (builtins.match ".*templates/.*$" path != null)
            || (builtins.match ".*tests/fixtures/.*$" path != null);

          src = lib.cleanSourceWith {
            src = ./.;
            filter = path: type: (schemaOrTemplateFilter path type) || (craneLib.filterCargoSources path type);
          };

          commonBuildInputs = [
            pkgs.zstd
            pkgs.zstd.dev
          ]
          ++ lib.optionals stdenv.hostPlatform.isDarwin [
            pkgs.apple-sdk_15
            pkgs.libiconv
          ];

          commonNativeBuildInputs = [
            pkgs.pkg-config
          ];

          commonArgs = {
            inherit src;
            strictDeps = true;
            nativeBuildInputs = commonNativeBuildInputs;
            buildInputs = commonBuildInputs;

            # Use system zstd where supported; rusqlite uses bundled SQLite for consistent schema behavior.
            ZSTD_SYS_USE_PKG_CONFIG = "1";
          };

          # Separate release and dev dependency caches so clippy/nextest/doc avoid full release LTO.
          releaseCargoArtifacts = lib.optionalAttrs hasCargoWorkspace (
            craneLib.buildDepsOnly (
              commonArgs
              // {
                doCheck = false;
              }
            )
          );

          devCargoArtifacts = lib.optionalAttrs hasCargoWorkspace (
            craneLib.buildDepsOnly (
              commonArgs
              // {
                CARGO_PROFILE = "dev";
              }
            )
          );

          abrufenPkg =
            if hasCargoWorkspace then
              craneLib.buildPackage (
                commonArgs
                // {
                  cargoArtifacts = releaseCargoArtifacts;
                  # Tests run in the dedicated abrufen-nextest check instead of duplicating here.
                  doCheck = false;
                  meta = {
                    description = "High-cohesion YAML-to-Anki compiler and linter (Schema v1)";
                    license = lib.licenses.mit;
                    mainProgram = "abrufen";
                  };
                }
              )
            else
              null;

          # Always-available check: validate schemas/abrufen.schema.json against Draft 2020-12 metaschema.
          schemaCheck =
            pkgs.runCommand "abrufen-schema-check"
              {
                nativeBuildInputs = [
                  pkgs.check-jsonschema
                  pkgs.jq
                ];
              }
              ''
                jq -e '."$schema" == "https://json-schema.org/draft/2020-12/schema" and .properties.schema_version.const == 1' \
                  ${./schemas/abrufen.schema.json} > /dev/null
                check-jsonschema --check-metaschema ${./schemas/abrufen.schema.json}
                touch "$out"
              '';

          # Always-available check: enforce uniform YAML 1.2 formatting across repo YAML files.
          yamlLintCheck =
            pkgs.runCommand "abrufen-yamllint-check"
              {
                nativeBuildInputs = [ pkgs.yamllint ];
              }
              ''
                yamllint --strict -c ${./.yamllint.yml}                   ${./.yamllint.yml}                   ${./decks}                   ${lib.optionalString (builtins.pathExists ./.github) "${./.github}"}
                touch "$out"
              '';

          cargoChecks = lib.optionalAttrs hasCargoWorkspace {
            abrufen-build = abrufenPkg;

            abrufen-clippy = craneLib.cargoClippy (
              commonArgs
              // {
                cargoArtifacts = devCargoArtifacts;
                CARGO_PROFILE = "dev";
                doInstallCargoArtifacts = false;
                cargoClippyExtraArgs = "--workspace --all-targets --all-features -- --deny warnings";
              }
            );

            abrufen-doc = craneLib.cargoDoc (
              commonArgs
              // {
                cargoArtifacts = devCargoArtifacts;
                CARGO_PROFILE = "dev";
                doInstallCargoArtifacts = false;
                RUSTDOCFLAGS = "--deny warnings";
              }
            );

            abrufen-nextest = craneLib.cargoNextest (
              commonArgs
              // {
                cargoArtifacts = devCargoArtifacts;
                CARGO_PROFILE = "dev";
                doInstallCargoArtifacts = false;
                nativeBuildInputs = commonNativeBuildInputs ++ [ pkgs.python3 ];
                cargoExtraArgs = "--locked";
                partitions = 1;
                partitionType = "count";
              }
            );

            abrufen-audit = craneLib.cargoAudit {
              inherit src;
              inherit (inputs) advisory-db;
            };
          };

          devTools = [
            # Rust workflow tools
            pkgs.cargo-audit
            pkgs.cargo-deny
            pkgs.cargo-expand
            pkgs.cargo-insta
            pkgs.cargo-llvm-cov
            pkgs.cargo-nextest
            pkgs.cargo-watch
            pkgs.taplo

            # Schema, YAML, JSON, and SQLite inspection tools
            pkgs.check-jsonschema
            pkgs.jq
            pkgs.sqlite
            pkgs.yaml-language-server
            pkgs.yamllint

            # Nix linting
            pkgs.statix
          ];
        in
        {
          _module.args.pkgs = import nixpkgs {
            inherit system;
            overlays = [ (import inputs.rust-overlay) ];
          };

          treefmt = {
            projectRootFile = "flake.nix";
            settings.global.excludes = [
              ".agents/**"
            ];
            programs = {
              nixfmt.enable = true;
              rustfmt = {
                enable = true;
                package = ciRustToolchain;
              };
              taplo.enable = true;
            };
          };

          packages = lib.optionalAttrs hasCargoWorkspace {
            abrufen = abrufenPkg;
            default = abrufenPkg;
          };

          apps = lib.optionalAttrs hasCargoWorkspace {
            default = {
              type = "app";
              program = lib.getExe abrufenPkg;
            };
          };

          checks = {
            abrufen-schema = schemaCheck;
            abrufen-yamllint = yamlLintCheck;
          }
          // cargoChecks;

          devshells.default = {
            name = "abrufen";
            motd = ''
              {bold}{14}abrufen dev shell{reset}
              Run {bold}menu{reset} to list available commands.
            '';

            env = [
              {
                name = "PYTHONPATH";
                unset = true;
              }
              {
                name = "RUST_BACKTRACE";
                value = "1";
              }
              {
                name = "RUST_LOG";
                value = "abrufen=debug";
              }
              {
                name = "ZSTD_SYS_USE_PKG_CONFIG";
                value = "1";
              }
              {
                name = "PKG_CONFIG_PATH";
                value = "${pkgs.zstd.dev}/lib/pkgconfig";
              }
            ]
            ++ lib.optionals stdenv.hostPlatform.isLinux [
              {
                name = "NIX_CFLAGS_LINK_${moldCc.suffixSalt}";
                value = "-fuse-ld=mold";
              }
            ];

            packages = [
              devRustToolchain
              moldCc
            ]
            ++ devTools
            ++ commonBuildInputs
            ++ commonNativeBuildInputs;

            commands = [
              # ci
              {
                category = "ci";
                name = "check";
                help = "Run all Nix flake checks (schema, formatting, and Cargo checks)";
                command = "nix flake check";
              }
              {
                category = "ci";
                name = "clippy";
                help = "Run clippy across the workspace with warnings denied";
                command = "cargo clippy --workspace --all-targets --all-features -- -D warnings";
              }
              {
                category = "ci";
                name = "fmt";
                help = "Format Nix, Rust, and TOML files via treefmt";
                command = "nix fmt";
              }
              {
                category = "ci";
                name = "schema-check";
                help = "Validate schemas/abrufen.schema.json against Draft 2020-12";
                command = "check-jsonschema --check-metaschema schemas/abrufen.schema.json";
              }
              {
                category = "ci";
                name = "tests";
                help = "Run workspace tests with cargo-nextest and doctests";
                command = "cargo nextest run --workspace && cargo test --workspace --doc";
              }
              {
                category = "ci";
                name = "yaml-lint";
                help = "Lint all tracked YAML files against .yamllint.yml";
                command = "git ls-files -z '*.yaml' '*.yml' | xargs -0 yamllint --strict -c .yamllint.yml";
              }

              # deps
              {
                category = "deps";
                name = "update-flake";
                help = "Update flake.lock inputs";
                command = "nix flake update";
              }
            ];
          };
        };
    };
}
