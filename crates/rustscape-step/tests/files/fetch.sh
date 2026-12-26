#!/bin/sh
# Fetches parts from several CAD programs for the comparison in
# public_parts.rs. They are not stored in this project: everything goes into
# the given directory, which must not be below the repository.
# `sh fetch.sh DIRECTORY`
#
# - Test models with product data of the National Institute of Standards and
#   Technology (NIST) of the USA, public domain; 13 MB, all in one archive.
# - Samples of the project STEPcode, from I-DEAS, CoCreate, CATIA V5 and Open
#   CASCADE. The files do not say under which licence they are.
# - Samples of the project truck, parts of the ABC data set made with Onshape.
#   The files do not say under which licence they are.
set -eu

if [ $# -ne 1 ]; then
    echo "usage: sh fetch.sh DIRECTORY" >&2
    exit 2
fi
mkdir -p "$1"
place=$(cd "$1" && pwd -P)
repository=$(cd "$(dirname "$0")/../../../.." && pwd -P)
case "$place/" in
"$repository"/*)
    echo "$place is below the repository, where these parts may not be stored" >&2
    rmdir "$place" 2>/dev/null || true
    exit 2
    ;;
esac
stepcode=https://raw.githubusercontent.com/stepcode/stepcode/24783b448511b8f6bce2829286a3f00015430236/data/ap214e3
truck=https://raw.githubusercontent.com/ricosjp/resources4truck/9bf9de1426c5fc2f2b8d63f501dca0d3c53ebd91/step
nist=https://raw.githubusercontent.com/usnistgov/SFA/67d4a82ead56166f0e5a8de6dadafc1c2e5b9111/Release

# check NAME SHA256
check() {
    found=$(shasum -a 256 "$place/$1" | cut -d ' ' -f 1)
    if [ "$found" != "$2" ]; then
        rm "$place/$1"
        echo "$1 is not the file that was checked: its SHA-256 is $found" >&2
        exit 1
    fi
}

# fetch NAME SHA256 URL
fetch() {
    if [ ! -f "$place/$1" ]; then
        echo "fetching $1"
        curl --fail --silent --show-error --location --output "$place/$1.part" "$3"
        mv "$place/$1.part" "$place/$1"
    fi
    check "$1" "$2"
}

# unpack NAME SHA256
unpack() {
    if [ ! -f "$place/$1" ]; then
        unzip -p "$place/nist.zip" "*/$1" >"$place/$1"
    fi
    check "$1" "$2"
}

fetch as1-oc-214.stp 038be659c54b16c9f3da8d7b2da7b63e3fd8879d3abe5b7826108336a7c0bae9 \
    "$stepcode/as1-oc-214.stp"
fetch dm1-id-214.stp 25e727cdc4d738064da7907d604bd4ceeb4e941c6fdc201f3df04c0b94671661 \
    "$stepcode/dm1-id-214.stp"
fetch io1-cm-214.stp eb234e26bca411a6da39c311e74d5a47b5e7a1248ae589a3a86cd2dee1f91f9b \
    "$stepcode/io1-cm-214.stp"
fetch sg1-c5-214.stp 227467b4584d3bd5ddf5c96906649cb2f0f62901fbfb00c3993a17e49155e539 \
    "$stepcode/sg1-c5-214.stp"
fetch FOOT_BACK_000.stp 06c85ba9f9082005c9ec86f04e3e615814a24d4ba839977194c3961d004f0591 \
    "$stepcode/s1-c5-214/FOOT_BACK_000.stp"
fetch HEAD_FRONT.stp b56a39bc77bbca33b39114bd40bf300a7ed02559bf8e967ae742296d44d4b5bd \
    "$stepcode/s1-c5-214/HEAD_FRONT.stp"
fetch MAINBODY_BACK.stp 793567a2d1df1426a1f312edf4e14985f7910855395c964266217f89e99451c4 \
    "$stepcode/s1-c5-214/MAINBODY_BACK.stp"
fetch TAIL_TURBINE.stp 19f11d26b86381b5a6ea18f6c4d78173d99d6398546a81b304d1a789380639a5 \
    "$stepcode/s1-c5-214/TAIL_TURBINE.stp"
fetch abc-0000.step 73411ebbcc0afa5fa742b331ce1be4450b34c9b367b75aedccc47e21798fb6dc \
    "$truck/abc-0000.step"
fetch abc-0006.step 5b0a309b468874e023681903bd6208479f6ea80064d9c17e08873e921732a0fe \
    "$truck/abc-0006.step"
fetch abc-0035.step cb9dec2c45b414425814f8eb1073623740dbff71f1a4188483a7bd661645d031 \
    "$truck/abc-0035.step"
fetch nist.zip 1fb91bb8ff0fe02032b948fda0775bc74591cd0bebc0988347d32574e5884f90 \
    "$nist/NIST-PMI-STEP-Files.zip"
unpack nist_ctc_01_asme1_rd.stp e081d518484d5c708c6729353237f94a7d97da2b74a10d60d4c0d146d67a5855
unpack nist_ctc_02_asme1_ap242-e2.stp 99a0a2079ddeb64d05c2432cbe931fa17c89da60d8b0bcb0b11bd0ed94fa2e68
unpack nist_ctc_02_asme1_rc.stp e6df6d0ed68fd8a91bd3f8360c7047f2af3d61068b89050d84423fe8ddb93bcf
unpack nist_ctc_03_asme1_ap242-e2.stp 196b665776e759282f80fc8fb27d7bceb995df77cf78b7ce48347535a4d6cb5f
unpack nist_ctc_03_asme1_rc.stp 95a775b1acdbc34de11319cb83b4cf6c6fdd7de8cbfc4af2d0afe5d3565cfdf8
unpack nist_ctc_05_asme1_rd.stp 5140b8f41fa1d0a069ea978e28c92a597f47220d0a11e667b79ff5f7c7243b86
unpack nist_ftc_07_asme1_ap242-e2.stp aa8115c12e12a99cc439477cbfd222916f9ec629fbb3c9002b18e0c264c9a892
unpack nist_ftc_11_asme1_rb.stp a5abfea460499dc31bc812aca68917948a117565fea4f5a080e36eb32f39650d
unpack nist_stc_10_asme1_ap242-e2.stp fba4f46cab1ce1402362038036884631b4a41afe1c9efc5681d358c39db7ed5f
echo "RUSTSCAPE_PARTS=$place cargo test -p rustscape-step --test public_parts -- --ignored"
