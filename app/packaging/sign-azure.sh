#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Subspace Systems

# Signs Windows programs in place with Azure Artifact Signing, through jsign
# (https://ebourg.github.io/jsign/). The Release workflow gives it to release.sh as
# DRYDOCK_SIGN_COMMAND; see docs/releasing.md, "Code signing".
#
# Usage: sign-azure.sh FILE...
#
# Environment:
#   AZURE_SIGNING_ENDPOINT  the account's regional endpoint host, e.g. wus2.codesigning.azure.net
#   AZURE_SIGNING_ACCOUNT   the Artifact Signing account
#   AZURE_SIGNING_PROFILE   its certificate profile
#   JSIGN_JAR               jsign's all-in-one jar
#
# Needs java, and the Azure CLI signed in as an identity that has the "Artifact Signing
# Certificate Profile Signer" role on the profile. The certificates last three days, so every
# signature is timestamped.

set -euo pipefail

if [ $# -eq 0 ]; then
    echo "usage: sign-azure.sh FILE..." >&2
    exit 2
fi

for name in AZURE_SIGNING_ENDPOINT AZURE_SIGNING_ACCOUNT AZURE_SIGNING_PROFILE JSIGN_JAR; do
    if [ -z "${!name:-}" ]; then
        echo "sign-azure.sh: $name is not set" >&2
        exit 2
    fi
done

token=$(az account get-access-token --resource https://codesigning.azure.net \
    --query accessToken --output tsv)
if [ -z "$token" ]; then
    echo "sign-azure.sh: the Azure CLI gave no access token" >&2
    exit 1
fi

# jsign reads the token from the environment (env:), so it never appears on a command line.
SIGN_AZURE_TOKEN=$token java -jar "$JSIGN_JAR" \
    --storetype TRUSTEDSIGNING \
    --keystore "$AZURE_SIGNING_ENDPOINT" \
    --storepass env:SIGN_AZURE_TOKEN \
    --alias "$AZURE_SIGNING_ACCOUNT/$AZURE_SIGNING_PROFILE" \
    --tsaurl http://timestamp.acs.microsoft.com \
    --tsmode RFC3161 \
    --name "Subspace Drydock" \
    --url https://github.com/subspacesystems/drydock \
    "$@"
