# Writes <OutDir>\rw.ld and <OutDir>\rw.specs: wut's linker script and specs with one change, for builds with
# more than ~32 MB of code (build-wiiu.ps1 -Fast).
# Why: crti/crtn build __init and __fini out of .init / .fini fragments that fall through into each other. When the
# function a fragment calls (crtend's __do_global_ctors_aux, crtbegin's __do_global_dtors_aux) is more than 32 MB
# away, ld puts a long-branch stub right after the "bl" inside the fragment; the call returns into the stub and
# loops forever before main. So .init, .fini, crtbegin/crtend and libgcc go first in .text.
param([Parameter(Mandatory)][string]$OutDir)
$ErrorActionPreference = 'Stop'
$wut = Join-Path (Split-Path (Split-Path (Split-Path $PSScriptRoot))) 'buildtools\msys64\opt\devkitpro\wut\share'
$ld = [IO.File]::ReadAllText("$wut\wut.ld").Replace("`r`n", "`n")
$init = "      KEEP (*(SORT_NONE(.init)))`n"
$fini = "      KEEP (*(SORT_NONE(.fini)))`n"
if (-not $ld.Contains($init) -or -not $ld.Contains($fini)) { throw "wut.ld changed: .init/.fini lines not found" }
$ld = $ld.Replace($fini, "")
$ld = $ld.Replace($init, $init + $fini +
    "      *crtbegin*.o(.text .text.*)`n" +
    "      *crtend*.o(.text .text.*)`n" +
    "      *libgcc.a:*(.text .text.*)`n")
$ldPath = Join-Path $OutDir 'rw.ld'
[IO.File]::WriteAllText($ldPath, $ld)
$specs = [IO.File]::ReadAllText("$wut\wut.specs")
$t = '-T %:getenv(DEVKITPRO /wut/share/wut.ld)'
if (-not $specs.Contains($t)) { throw "wut.specs changed: -T line not found" }
$specs = $specs.Replace($t, '-T ' + $ldPath.Replace('\', '/'))
[IO.File]::WriteAllText((Join-Path $OutDir 'rw.specs'), $specs)
