param([switch]$SkipBuild, [string]$OutputDirectory = '../release/InkstoneReader')
$ErrorActionPreference = 'Stop'
# 编译独立 Rust 程序，任何失败都停止打包。
if (-not $SkipBuild) {
    cargo build --release --locked --manifest-path "$PSScriptRoot/Cargo.toml" -j 2
    if ($LASTEXITCODE -ne 0) { throw 'Rust build failed' }
}
$readerOutput = Join-Path $PSScriptRoot $OutputDirectory
New-Item -ItemType Directory -Force -Path $readerOutput | Out-Null
Copy-Item -LiteralPath "$PSScriptRoot/target/release/inkstone-reader.exe" -Destination "$readerOutput/InkstoneReader.exe"
Copy-Item -LiteralPath "$PSScriptRoot/使用说明-0.6.3.txt" -Destination "$readerOutput/使用说明.txt"
Copy-Item -LiteralPath "$PSScriptRoot/assets/welcome.md" -Destination "$readerOutput/阅读示例.md"
Copy-Item -LiteralPath "$PSScriptRoot/assets/icon.ico" -Destination "$readerOutput/InkstoneReader.ico"
Copy-Item -LiteralPath "$PSScriptRoot/assets/icon.png" -Destination "$readerOutput/图标.png"
Copy-Item -LiteralPath "$PSScriptRoot/更新说明-0.6.3.txt" -Destination "$readerOutput/更新说明.txt"
# 生成可选的每用户 OpenWith 注册文件，不修改 Windows 保护的 UserChoice。
$readerExe = (Resolve-Path "$readerOutput/InkstoneReader.exe").Path.Replace('\', '\\')
$readerRegistration = @"
Windows Registry Editor Version 5.00

[HKEY_CURRENT_USER\Software\Classes\Applications\InkstoneReader.exe]
"FriendlyAppName"="Inkstone Markdown Reader"

[HKEY_CURRENT_USER\Software\Classes\Applications\InkstoneReader.exe\shell\open\command]
@="\"$readerExe\" \"%1\""

[HKEY_CURRENT_USER\Software\Classes\Applications\InkstoneReader.exe\SupportedTypes]
".md"=""
".markdown"=""
".mdown"=""

[HKEY_CURRENT_USER\Software\Classes\.md\OpenWithList\InkstoneReader.exe]
"@
Set-Content -LiteralPath "$readerOutput/添加到打开方式.reg" -Value $readerRegistration -Encoding Unicode
Get-Item -LiteralPath "$readerOutput/InkstoneReader.exe"

# 打包局部依赖补丁的许可和原生界面预览。
$licenseOutput = Join-Path $readerOutput 'licenses'
New-Item -ItemType Directory -Force -Path $licenseOutput | Out-Null
foreach ($crateName in @('egui_commonmark', 'egui_commonmark_backend')) {
    Copy-Item -LiteralPath "$PSScriptRoot/vendor/$crateName/LICENSE-MIT" -Destination "$licenseOutput/$crateName-MIT.txt"
    Copy-Item -LiteralPath "$PSScriptRoot/vendor/$crateName/LICENSE-APACHE" -Destination "$licenseOutput/$crateName-APACHE.txt"
    Copy-Item -LiteralPath "$PSScriptRoot/vendor/$crateName/INKSTONE-PATCH.txt" -Destination "$licenseOutput/$crateName-PATCH.txt"
}
if (Test-Path -LiteralPath "$PSScriptRoot/verification/word-ribbon.png") {
    Copy-Item -LiteralPath "$PSScriptRoot/verification/word-ribbon.png" -Destination "$readerOutput/界面预览.png"
}
if (Test-Path -LiteralPath "$PSScriptRoot/verification/acceptance-0.6.3.txt") {
    Copy-Item -LiteralPath "$PSScriptRoot/verification/acceptance-0.6.3.txt" -Destination "$readerOutput/验收记录.txt"
}
