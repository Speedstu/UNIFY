param([string]$Flavor="normal")
$ErrorActionPreference='Continue'
 $r=$PSScriptRoot;$app="$r\app";$out="$r\build";$t="$r\tools"
$env:JAVA_HOME=(Get-ChildItem "$t\jdk" -Directory | Select-Object -First 1).FullName
$env:Path="$env:JAVA_HOME\bin;$env:Path";$env:TEMP="$r\tmp";$env:TMP=$env:TEMP
$bt="$t\sdk\build-tools\35.0.0";$jar="$t\sdk\platforms\android-35\android.jar"
function Require-Exit($name){if($LASTEXITCODE -ne 0){throw "$name failed ($LASTEXITCODE)"}}
New-Item -ItemType Directory -Force "$out\classes","$out\dex","$out\keys"|Out-Null
& "$bt\aapt2.exe" compile --dir "$app\res" -o "$out\compiled.zip";Require-Exit 'aapt2 compile'
 $manifest="$app\AndroidManifest.xml";$output="$r\UNIFY-Android.apk";if($Flavor -eq "origin"){ $manifest="$out\OriginManifest.xml";$xml=[IO.File]::ReadAllText("$app\AndroidManifest.xml").Replace('package="tech.speedstu.unify"','package="cn.missevan"').Replace('android:authorities="tech.speedstu.unify.updates"','android:authorities="cn.missevan.updates"');[IO.File]::WriteAllText($manifest,$xml,[Text.UTF8Encoding]::new($false));$output="$r\UNIFY-OriginOS.apk"}
& "$bt\aapt2.exe" link -I $jar --manifest $manifest --min-sdk-version 24 --target-sdk-version 34 -o "$out\unsigned.apk" "$out\compiled.zip";Require-Exit 'aapt2 link'
& "$env:JAVA_HOME\bin\javac.exe" -encoding UTF-8 -source 8 -target 8 -classpath $jar -d "$out\classes" "$app\src\tech\speedstu\unify\MainActivity.java" "$app\src\tech\speedstu\unify\UnifyMediaService.java" "$app\src\tech\speedstu\unify\UpdateManager.java";Require-Exit 'javac'
& "$env:JAVA_HOME\bin\jar.exe" cf "$out\classes.jar" -C "$out\classes" .;Require-Exit 'jar'
& "$bt\d8.bat" --lib $jar --min-api 24 --output "$out\dex" "$out\classes.jar";Require-Exit 'd8'
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$apk=[IO.Compression.ZipFile]::Open("$out\unsigned.apk",[IO.Compression.ZipArchiveMode]::Update)
try{
 [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($apk,"$out\dex\classes.dex","classes.dex",[IO.Compression.CompressionLevel]::Optimal)|Out-Null
 $so="$r\target\aarch64-linux-android\release\libunify_android.so"
 if(!(Test-Path $so)){throw 'Missing ARM64 Rust library'}
 [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($apk,$so,"lib/arm64-v8a/libunify_android.so",[IO.Compression.CompressionLevel]::Optimal)|Out-Null
}finally{$apk.Dispose()}
& "$bt\zipalign.exe" -P 16 -f 4 "$out\unsigned.apk" "$out\aligned.apk";Require-Exit 'zipalign'
$ks="$out\keys\unify-release.p12";$pw="$out\keys\password.txt"
if(!(Test-Path $ks)){
 $b=New-Object byte[] 32;$rng=[Security.Cryptography.RandomNumberGenerator]::Create();$rng.GetBytes($b);$rng.Dispose();$secret=[Convert]::ToBase64String($b)
 [IO.File]::WriteAllText($pw,$secret,[Text.UTF8Encoding]::new($false))
 & "$env:JAVA_HOME\bin\keytool.exe" -genkeypair -keystore $ks -storetype PKCS12 -storepass $secret -keypass $secret -alias unify -keyalg RSA -keysize 3072 -validity 10000 -dname 'CN=UNIFY, O=Speedstu' -noprompt;Require-Exit 'keytool'
}
$env:UNIFY_SIGN_PASS=[IO.File]::ReadAllText($pw).Trim()
& "$bt\apksigner.bat" sign --ks $ks --ks-key-alias unify --ks-pass "env:UNIFY_SIGN_PASS" --key-pass "env:UNIFY_SIGN_PASS" --v2-signing-enabled true --v3-signing-enabled true --out $output "$out\aligned.apk";Require-Exit 'apksigner'
& "$bt\apksigner.bat" verify --verbose --print-certs $output;Require-Exit 'signature verification'
& "$bt\zipalign.exe" -c -P 16 4 $output;Require-Exit 'zipalign verification'
& "$bt\aapt.exe" dump badging $output
Get-Item $output | Select FullName,Length
Get-FileHash $output -Algorithm SHA256|Select Hash
