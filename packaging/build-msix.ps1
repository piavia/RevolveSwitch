# Збирає пакет MSIX для Microsoft Store: target\msix\RevolveSwitch_<версія>_x64.msix.
# Name, Publisher і PublisherDisplayName - з Partner Center (Product management ->
# Product identity). Вони не секретні: є в кожному опублікованому пакеті.
# Пакет не підписується: для Store його підписує Microsoft.
# -Register - встановити розпакований пакет на цьому ПК (потрібен режим розробника).
param(
    [string]$Name = 'piavia.RevolveSwitch',
    [string]$Publisher = 'CN=EAEA49FD-5DC6-48E8-B02E-35DE74234E46',
    [string]$PublisherDisplayName = 'piavia',
    [string]$Version,
    [switch]$Register
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
Set-Location $root

function Invoke-Tool([string]$Tool) {
    & $Tool @args
    if ($LASTEXITCODE -ne 0) { throw "$Tool : код $LASTEXITCODE" }
}

# Store вимагає чотири числа, останнє - 0; кожна наступна подача - з більшою версією.
if (-not $Version) {
    $match = Select-String -Path Cargo.toml -Pattern '^version = "(\d+\.\d+\.\d+)'
    $Version = $match.Matches[0].Groups[1].Value + '.0'
}

$sdk = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\makeappx.exe" |
    Sort-Object { [version]$_.Directory.Parent.Name } |
    Select-Object -Last 1
if (-not $sdk) { throw 'Не знайдено Windows SDK (makeappx.exe).' }
$makeappx = $sdk.FullName
$makepri = Join-Path $sdk.DirectoryName 'makepri.exe'

$out = Join-Path $root 'target\msix'
$stage = Join-Path $out 'stage'
# Окрема папка збірки: запущена зі звичайної target\release копія не заважає.
$build = Join-Path $out 'build'

Invoke-Tool cargo build --release --target-dir $build

if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force "$stage\Assets" | Out-Null
Copy-Item "$build\release\revolve-switch.exe" $stage

$env:REVOLVE_MSIX_ASSETS = "$stage\Assets"
Invoke-Tool cargo test --target-dir $build msix_assets '--' --ignored
Remove-Item Env:\REVOLVE_MSIX_ASSETS
if (-not (Test-Path "$stage\Assets\StoreLogo.scale-100.png")) { throw 'Логотипи не створено.' }

$manifest = Get-Content "$PSScriptRoot\AppxManifest.xml" -Raw -Encoding UTF8
foreach ($pair in @{
        Name                 = $Name
        Publisher            = $Publisher
        PublisherDisplayName = $PublisherDisplayName
        Version              = $Version
    }.GetEnumerator()) {
    $manifest = $manifest.Replace("{$($pair.Key)}", [Security.SecurityElement]::Escape($pair.Value))
}
[IO.File]::WriteAllText("$stage\AppxManifest.xml", $manifest)

# Індекс ресурсів: без нього Windows не знайде логотипи з масштабом у назві.
$priconfig = Join-Path $out 'priconfig.xml'
Invoke-Tool $makepri createconfig /cf $priconfig /dq en-US /o
[xml]$config = Get-Content $priconfig -Raw
# Без розділу <packaging> усе потрапляє в один resources.pri, а не в окремі за масштабом.
$packaging = $config.resources.packaging
if ($packaging) { [void]$config.resources.RemoveChild($packaging) }
$config.Save($priconfig)
Invoke-Tool $makepri new /pr $stage /cf $priconfig /mn "$stage\AppxManifest.xml" /of "$stage\resources.pri" /o

$package = Join-Path $out "RevolveSwitch_${Version}_x64.msix"
Invoke-Tool $makeappx pack /d $stage /p $package /o
Write-Host "Пакет: $package"

if ($Register) { Add-AppxPackage -Register "$stage\AppxManifest.xml" }
