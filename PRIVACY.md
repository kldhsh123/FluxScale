# FluxScale privacy policy

FluxScale processes captured frames locally on your Windows PC. Window capture reads the selected window. Desktop capture can include other windows visible over the selected region. Camera compensation uses mouse input locally. The app does not send captured frames or diagnostics to the developer.

FluxScale reads window titles and process information to list and match applications. Saved profiles can include program names, executable paths, a hash of the window title, shortcuts and settings. Engine logs include GPU details, rendering settings and errors, which can contain local paths. Optional CSV logging records performance measurements. Review logs before sharing them.

Store installations keep profiles and logs in the app's LocalState folder. Standalone builds use the FluxScale folder under Local App Data. Use Settings to open the log folder or clear engine logs. Delete CSV files separately. Delete game profiles through the profile menu. Uninstalling the Store app normally removes its local data.

Standalone builds check GitHub Releases at startup by default. You can disable this in Software Settings. GitHub receives your IP address and the application user agent. Store builds omit the GitHub updater and only check for Microsoft Store package updates through Windows Store services when you select Check for updates in Software Settings.

External sites and the Microsoft Store have their own privacy policies. For questions contact [kldhsh123 through the project](https://github.com/kldhsh123/FluxScale/issues). Issues are public, so omit personal information.
