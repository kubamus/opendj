# winget

The manifests in `0.9.7/` add openDJ to the [Windows Package Manager](https://github.com/microsoft/winget-pkgs), so Windows users can `winget install openDJ`.

To submit it (once, by a maintainer): copy the three files to `manifests/o/OpenwaveStudio/openDJ/0.9.7/` in a fork of microsoft/winget-pkgs, run `winget validate` on the folder (and `winget install --manifest <folder>` in Windows Sandbox to try it), then open the pull request. Later versions can be sent with `wingetcreate update OpenwaveStudio.openDJ --version <ver> --urls <setup.exe url> --submit`.

The setup is Inno Setup (`res/windows/opendj.iss`), installs per user, and keeps its AppId across versions, so winget sees new versions as upgrades.
