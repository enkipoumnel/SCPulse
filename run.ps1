$CargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
$LlvmMingw = Get-ChildItem "$env:LOCALAPPDATA\Microsoft\WinGet\Packages\MartinStorsjo.LLVM-MinGW.UCRT*" -Recurse -Filter "x86_64-w64-mingw32-clang.exe" -ErrorAction SilentlyContinue | Select-Object -First 1

if ($LlvmMingw -and ($env:PATH -notlike "*$($LlvmMingw.DirectoryName)*")) {
    $env:PATH = "$($LlvmMingw.DirectoryName);$env:PATH"
}
if ($env:PATH -notlike "*$CargoBin*") {
    $env:PATH = "$CargoBin;$env:PATH"
}

cargo run --release -p scpulse-app -- @args
