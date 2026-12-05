// tangle's release does not use @semantic-release/github. npm "overrides" swap it for this stub so
// its dependency tree is never installed (see tools/release/README.md). Loading it means a
// plugin list tangle did not write is running, so stop rather than skip release steps.
throw new Error("@semantic-release/github is stubbed out in tools/release: tangle's .releaserc.json does not use it");
