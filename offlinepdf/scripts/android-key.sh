#!/usr/bin/env bash
# Makes the key that signs the Android app, once, outside of the repository's tracked files. Losing it means that
# an update cannot be installed over an earlier version, so keep a copy of the folder .dev/android/key.
. "$(dirname "$0")/android-env.sh"
dir="$ROOT/.dev/android/key"; mkdir -p "$dir"
[ -f "$dir/offlinepdf.jks" ] && { echo "The key exists already: $dir"; exit 0; }
python -c "import secrets,sys; open(sys.argv[1],'w').write(secrets.token_urlsafe(32))" "$dir/offlinepdf.jks.txt"
"$JAVA_HOME/bin/keytool" -genkeypair -keystore "$dir/offlinepdf.jks" -alias offlinepdf -keyalg RSA -keysize 4096 -validity 10950 \
  -storepass:file "$dir/offlinepdf.jks.txt" -keypass:file "$dir/offlinepdf.jks.txt" -dname "CN=OfflinePDF" 2>&1 | tail -3
ls -l "$dir"
