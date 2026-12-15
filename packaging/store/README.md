# Microsoft Store submission

Run the following commands in PowerShell from the repository root on x64 Windows.

```powershell
./build.ps1 -Test
./packaging/store.ps1
```

The SDK's MakeAppx validates and packages the self-contained build. Pass -MakeAppx with the full executable path if discovery fails. Upload the local file `artifacts/FluxScale-<version>-x64.msix` manually in Partner Center. Increase the first three numeric version components for updates as needed. The fourth component is reserved for the Store. Pre-release suffixes do not change the package version.

## Certification notes

FluxScale requires runFullTrust to run its WinUI desktop interface and bundled Rust rendering process, enumerate desktop windows, capture a selected game or desktop region using Windows Graphics Capture or DXGI, and present a click-through DirectX overlay. The processes exchange commands locally over standard streams. The optional startup task is disabled by default. No administrator privileges are requested.

Test on Windows 10 build 19041 or later with a DirectX 12 GPU. Open a windowed video player playing unprotected content. Launch FluxScale, select the player, choose Balanced and Windowed preview, then Start. Check the preview, pause, resume and stop. Test fullscreen with the player focused. Verify startup opt-in, log access and profile persistence after restart.

Use a trusted test-signed copy in a test environment or a Store flight for installed testing. Check the Microsoft.VCLibs.140.00.UWPDesktop dependency. Run the Windows App Certification Kit on the installed package. Verify the published privacy policy URL and model distribution terms before submission.
