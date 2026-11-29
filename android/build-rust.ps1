$ErrorActionPreference='Continue'
 $r=$PSScriptRoot;$bin="$r\tools\ndk\android-ndk-r27d\toolchains\llvm\prebuilt\windows-x86_64\bin"
$env:CARGO_TARGET_DIR="$r\target";$env:TEMP="$r\tmp";$env:TMP=$env:TEMP
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$bin\clang.exe"
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS='-C link-arg=--target=aarch64-linux-android24 -C link-arg=-Wl,-z,max-page-size=16384'
$env:CC_aarch64_linux_android="$bin\clang.exe"
$env:CFLAGS_aarch64_linux_android='--target=aarch64-linux-android24'
$env:AR_aarch64_linux_android="$bin\llvm-ar.exe"
Set-Location "$r\rust"
cargo build --release --target aarch64-linux-android --lib -j 6 *> "$r\rust-build.log"
$c=$LASTEXITCODE;[IO.File]::WriteAllText("$r\rust-build.exit",[string]$c);exit $c