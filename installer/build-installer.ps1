# 실행 파일을 빌드하고 설치 프로그램과 SHA-256 파일을 artifacts\installer에 만듭니다.
[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$output = Join-Path $root 'artifacts\installer'

$compiler = @(
    (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe'),
    'C:\Program Files (x86)\Inno Setup 6\ISCC.exe',
    'C:\Program Files\Inno Setup 6\ISCC.exe'
) | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
if (-not $compiler) {
    throw 'Inno Setup 6 컴파일러를 찾을 수 없습니다. winget install --id JRSoftware.InnoSetup -e 로 설치해 주세요.'
}

Push-Location $root
try {
    & cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw '빌드가 실패했습니다.' }
}
finally {
    Pop-Location
}

& $compiler /Qp (Join-Path $PSScriptRoot 'GitHubReleaseWatcher.iss')
if ($LASTEXITCODE -ne 0) { throw '설치 프로그램 컴파일이 실패했습니다.' }

$version = (Get-Item -LiteralPath (Join-Path $root 'target\release\GitHubReleaseWatcher.exe')).VersionInfo
$name = 'GitHubReleaseWatcher-Setup-{0}.{1}.{2}.{3}.exe' -f $version.FileMajorPart, $version.FileMinorPart, $version.FileBuildPart, $version.FilePrivatePart
$installer = Get-Item -LiteralPath (Join-Path $output $name)
$hash = (Get-FileHash -LiteralPath $installer.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
"$hash  $name" | Set-Content -LiteralPath "$($installer.FullName).sha256" -Encoding ascii

Write-Host "설치 프로그램: $($installer.FullName)"
Write-Host "크기: $([math]::Round($installer.Length / 1MB, 2)) MB"
