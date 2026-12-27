# Which browser is built: Antarjāla, or Jñānadvāra with APP_BRAND=jnanadvara. For the iPhone's and the Mac's scripts, which
# source it with R, the repository. core/src/brand.rs is the same choice for what is written in Rust.
case "${APP_BRAND:-antarjala}" in
  antarjala) NAME=Antarjāla; PLAIN=Antarjala; SMALL=antarjala; ICON=AppIcon; SUB=; OWN=${OWN:-ios};;
  jnanadvara) NAME=Jñānadvāra; PLAIN=Jnanadvara; SMALL=jnanadvara; ICON=AppIcon-Jnanadvara; SUB=/jnanadvara; OWN=jnanadvara;;
  *) echo "APP_BRAND is antarjala or jnanadvara" >&2; exit 1;;
esac
APP_ID=$(sed -n 's/^PRODUCT_BUNDLE_IDENTIFIER = //p' "$R/os/$OWN.properties"); : "${APP_ID:?no PRODUCT_BUNDLE_IDENTIFIER in os/$OWN.properties}"
# What Rust makes, in a folder for each.
RUST=$R/target$SUB
