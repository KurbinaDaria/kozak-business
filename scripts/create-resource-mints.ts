/**
 * Script to create SPL Token-2022 resource mints with MetadataPointer extension.
 *
 * Each resource token uses the MetadataPointer extension to store
 * on-chain metadata (name, symbol, uri) directly in the mint account.
 *
 * Usage: npx ts-node scripts/create-resource-mints.ts
 */

import * as anchor from "@coral-xyz/anchor";
import {
  PublicKey,
  Keypair,
  SystemProgram,
  Transaction,
  sendAndConfirmTransaction,
} from "@solana/web3.js";
import {
  TOKEN_2022_PROGRAM_ID,
  createInitializeMintInstruction,
  getMintLen,
  ExtensionType,
  createInitializeMetadataPointerInstruction,
  TYPE_SIZE,
  LENGTH_SIZE,
} from "@solana/spl-token";
import {
  createInitializeInstruction,
  pack,
  TokenMetadata,
} from "@solana/spl-token-metadata";

/// Resource definitions matching the game specification.
const RESOURCES = [
  { name: "Дерево", symbol: "WOOD", uri: "https://kozak.business/metadata/wood.json" },
  { name: "Залізо", symbol: "IRON", uri: "https://kozak.business/metadata/iron.json" },
  { name: "Золото", symbol: "GOLD", uri: "https://kozak.business/metadata/gold.json" },
  { name: "Шкіра", symbol: "LEATHER", uri: "https://kozak.business/metadata/leather.json" },
  { name: "Камінь", symbol: "STONE", uri: "https://kozak.business/metadata/stone.json" },
  { name: "Алмаз", symbol: "DIAMOND", uri: "https://kozak.business/metadata/diamond.json" },
];

/**
 * Creates a Token-2022 mint with MetadataPointer extension.
 *
 * @param connection - Solana connection
 * @param payer - Transaction fee payer
 * @param mintAuthority - Authority allowed to mint tokens
 * @param name - Token name for metadata
 * @param symbol - Token symbol for metadata
 * @param uri - Token URI for metadata
 * @returns The new mint's public key
 */
async function createToken2022MintWithMetadata(
  connection: anchor.web3.Connection,
  payer: Keypair,
  mintAuthority: PublicKey,
  name: string,
  symbol: string,
  uri: string,
): Promise<PublicKey> {
  const mintKeypair = Keypair.generate();
  const mint = mintKeypair.publicKey;
  const decimals = 0;

  // Build metadata for size calculation
  const metadata: TokenMetadata = {
    mint: mint,
    name: name,
    symbol: symbol,
    uri: uri,
    additionalMetadata: [],
    updateAuthority: mintAuthority,
  };

  // Calculate space needed for mint + metadata pointer + metadata
  const mintLen = getMintLen([ExtensionType.MetadataPointer]);
  const metadataLen = TYPE_SIZE + LENGTH_SIZE + pack(metadata).length;
  const totalLen = mintLen + metadataLen;

  const lamports = await connection.getMinimumBalanceForRentExemption(totalLen);

  const transaction = new Transaction().add(
    // Create account
    SystemProgram.createAccount({
      fromPubkey: payer.publicKey,
      newAccountPubkey: mint,
      space: mintLen,
      lamports,
      programId: TOKEN_2022_PROGRAM_ID,
    }),
    // Initialize MetadataPointer extension (points to self)
    createInitializeMetadataPointerInstruction(
      mint,
      mintAuthority,
      mint, // metadata address = mint itself
      TOKEN_2022_PROGRAM_ID,
    ),
    // Initialize mint
    createInitializeMintInstruction(
      mint,
      decimals,
      mintAuthority,
      null, // no freeze authority
      TOKEN_2022_PROGRAM_ID,
    ),
    // Initialize metadata within the mint account
    createInitializeInstruction({
      programId: TOKEN_2022_PROGRAM_ID,
      mint: mint,
      metadata: mint,
      name: name,
      symbol: symbol,
      uri: uri,
      mintAuthority: mintAuthority,
      updateAuthority: mintAuthority,
    }),
  );

  await sendAndConfirmTransaction(connection, transaction, [payer, mintKeypair]);
  return mint;
}

/**
 * Creates a MagicToken mint (Token-2022) with MetadataPointer.
 */
async function createMagicTokenMint(
  connection: anchor.web3.Connection,
  payer: Keypair,
  mintAuthority: PublicKey,
): Promise<PublicKey> {
  return createToken2022MintWithMetadata(
    connection,
    payer,
    mintAuthority,
    "MagicToken",
    "MAGIC",
    "https://kozak.business/metadata/magic.json",
  );
}

async function main() {
  const provider = anchor.AnchorProvider.env();
  anchor.setProvider(provider);
  const payer = (provider.wallet as anchor.Wallet).payer;

  // Derive GameConfig PDA (mint authority for resources)
  const resourceManagerProgramId = new PublicKey("ResM1111111111111111111111111111111111111111");
  const [gameConfigPda] = PublicKey.findProgramAddressSync(
    [Buffer.from("game_config")],
    resourceManagerProgramId,
  );

  // Derive MagicToken mint authority PDA
  const magicTokenProgramId = new PublicKey("Magi1111111111111111111111111111111111111111");
  const [magicMintAuthority] = PublicKey.findProgramAddressSync(
    [Buffer.from("mint_authority")],
    magicTokenProgramId,
  );

  console.log("Creating resource mints with MetadataPointer (Token-2022)...");
  console.log("Game Config PDA (mint authority):", gameConfigPda.toBase58());
  console.log("");

  const mints: PublicKey[] = [];

  for (const resource of RESOURCES) {
    const mint = await createToken2022MintWithMetadata(
      provider.connection,
      payer,
      gameConfigPda,
      resource.name,
      resource.symbol,
      resource.uri,
    );
    mints.push(mint);
    console.log(`  ${resource.symbol} (${resource.name}): ${mint.toBase58()}`);
  }

  console.log("");
  console.log("Creating MagicToken mint (Token-2022)...");
  const magicMint = await createMagicTokenMint(
    provider.connection,
    payer,
    magicMintAuthority,
  );
  console.log(`  MAGIC (MagicToken): ${magicMint.toBase58()}`);

  console.log("");
  console.log("All mints created successfully!");
  console.log("");
  console.log("Resource mints:", mints.map((m) => m.toBase58()));
  console.log("MagicToken mint:", magicMint.toBase58());
}

main().catch(console.error);
