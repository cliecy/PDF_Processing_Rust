{
  description = "PDF Toolkit — a Tauri desktop application for processing PDFs";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.05";

  outputs = { self, nixpkgs }:
    let
      forLinux = nixpkgs.lib.genAttrs [ "x86_64-linux" "aarch64-linux" ];
    in {
      packages = forLinux (system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
          runtimeTools = [ pkgs.poppler-utils pkgs.xdg-utils ];
        in {
          default = pkgs.rustPlatform.buildRustPackage {
            pname = "pdf-toolkit";
            version = (builtins.fromJSON (builtins.readFile ./package.json)).version;
            src = pkgs.lib.cleanSource ./.;

            cargoLock.lockFile = ./src-tauri/Cargo.lock;
            cargoRoot = "src-tauri";
            buildAndTestSubdir = "src-tauri";
            npmDeps = pkgs.importNpmLock { npmRoot = ./.; };

            nativeBuildInputs = with pkgs; [
              pkg-config nodejs importNpmLock.npmConfigHook wrapGAppsHook3
            ];
            buildInputs = with pkgs; [ gtk3 webkitgtk_4_1 libsoup_3 ];

            preBuild = "npm run build";
            preFixup = ''
              gappsWrapperArgs+=(--prefix PATH : ${pkgs.lib.makeBinPath runtimeTools})
            '';

            meta.mainProgram = "pdf-toolkit";
          };
        });

      devShells = forLinux (system:
        let pkgs = nixpkgs.legacyPackages.${system};
        in {
          default = pkgs.mkShell {
            packages = with pkgs; [
              cargo rustc nodejs pkg-config gtk3 webkitgtk_4_1 libsoup_3
              poppler-utils xdg-utils
            ];
          };
        });
    };
}
