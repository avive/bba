// THE PAYMENT NETWORK THE DEPLOYMENT SETTLES ON, read at build time, as the
// docs build reads it (open/docs-site/site.config.mjs).
//
// `BBA_X402_NETWORK` is the server's own setting (bba-server's x402 rail,
// docs/api-spec.md), so one deployment environment gives the server and its
// pages the same network. The site knows two networks: Base (`eip155:8453`,
// real USDC) and Base Sepolia (`eip155:84532`, test USDC). Any other value
// fails the build, so no page has to guess whether the money is real.
//
// Unset, the default follows the build (founder, 14 December: testnet for
// local and test builds, mainnet for production): a local build
// (`IS_LOCAL_BUILD`, src/origins.ts) is for Base Sepolia, and a deploy build
// is for Base, where the launch runs. A test deployment sets eip155:84532.
//
// The build tools read `process.env` directly. In the browser and SSR
// bundles, `vite.config.ts` replaces the expression below with the value it
// read, so every bundle names the same network.

import { IS_LOCAL_BUILD } from "./origins.ts";

export interface X402Network {
  /** The CAIP-2 ID the server's `402` challenges name. */
  caip2: "eip155:8453" | "eip155:84532";
  /** The network's name in prose. */
  name: "Base" | "Base Sepolia";
  /** True when the network's USDC is test money with no value. */
  testnet: boolean;
  /** A short upper-case label for the demo's screens. */
  label: "BASE" | "TESTNET";
  /** The money in prose: "USDC" or "testnet USDC". */
  usdc: "USDC" | "testnet USDC";
}

const NETWORKS: Record<string, X402Network> = {
  "eip155:8453": { caip2: "eip155:8453", name: "Base", testnet: false, label: "BASE", usdc: "USDC" },
  "eip155:84532": {
    caip2: "eip155:84532",
    name: "Base Sepolia",
    testnet: true,
    label: "TESTNET",
    usdc: "testnet USDC",
  },
};

/** The network an unset `BBA_X402_NETWORK` means for this build. */
export const DEFAULT_X402_NETWORK = IS_LOCAL_BUILD ? "eip155:84532" : "eip155:8453";

function theNetwork(raw: string | undefined): X402Network {
  const value = (raw ?? "").trim().toLowerCase() || DEFAULT_X402_NETWORK;
  const network = NETWORKS[value];
  if (!network) {
    throw new Error(
      `BBA_X402_NETWORK=${raw}: the site knows only eip155:8453 (Base) and eip155:84532 (Base Sepolia)`,
    );
  }
  return network;
}

export const X402_NETWORK: X402Network = theNetwork(process.env.BBA_X402_NETWORK);
