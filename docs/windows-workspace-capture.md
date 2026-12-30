# Windows workspace capture

**Capture current desktop** records eligible windows on the active desktop. **Capture all desktops** records one group per desktop while leaving the active desktop in place. The latter combines top-level windows, DWM cloaking information and the public `IVirtualDesktopManager` window-to-desktop query. A window is captured once, under the owning desktop Windows reports. Shell infrastructure, app-cloaked windows, helper windows, Isle windows and windows without a usable identity are omitted.

Windows' public virtual desktop API does not enumerate desktops, give their order or names, or activate a desktop. Isle supplements window membership with Explorer's read-only desktop order, current desktop and name metadata when present. This metadata is an implementation detail of Windows. Without it, capture can only include desktops observed through their windows and cannot infer empty desktops or their ordering. Isle does not use private virtual desktop COM interfaces.

Restoring a captured workspace selects existing desktops by GUID and checks each switch. Isle can create a replacement when it can verify the desktop is missing. Windows assigns the replacement a new ID and places it at the end of its actual desktop order. Isle does not rename Windows desktops or close existing ones. A destination that cannot be verified is skipped. Windows can deny placement of elevated windows or cross-process desktop moves. A pinned window has no independent replica on each desktop, and single-instance apps may only activate an existing window.

The app picker uses the current user's AppsFolder view of Start Menu and registered app identities, plus valid executables registered in per-user and system App Paths. Store apps launch through their Shell identity. Portable executables can be added through **Browse executable**. Search uses the cached app names, executable names when Windows supplies them, and Shell identifiers. Icons load only for visible results and saved entries.

Workspace files retain their existing format. Window layouts can also store the minimized state, and existing layouts continue to load.

## Windows runtime fixture

With three existing virtual desktops, run these commands from the repository root in PowerShell. The test opens four disposable windows and temporarily switches between those desktops. It closes the fixture windows and returns to the desktop that was active at the start.

```powershell
$fixtureDir = Join-Path $PWD 'target\workspace-runtime'
New-Item -ItemType Directory -Path $fixtureDir -Force | Out-Null
$env:ISLE_WORKSPACE_TEST_EXE = Join-Path $fixtureDir 'IsleWorkspaceFixture.exe'
& "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe "/out:$env:ISLE_WORKSPACE_TEST_EXE" tests\windows\workspace-fixture.cs
cargo test --locked -p isle-windows workspace_machine_capture_and_restore -- --ignored --test-threads=1
```

The separate `workspace_machine_spotify_discovery_and_activation` test runs on a machine with Spotify, Chrome and Calculator installed. It starts or activates Spotify through the same Shell path the workspace launcher uses.
