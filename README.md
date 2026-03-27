# Козацький бізнес

Онлайн-гра на блокчейні Solana з крафтингом, маркетплейсом та ресурсами.
Побудована з використанням Anchor Framework та розгорнута на Solana Devnet.

## Архітектура

Проект складається з **6 on-chain програм**, які взаємодіють через CPI (Cross-Program Invocation):

```
┌─────────────────────────────────────────────────────────────────┐
│                      Козацький бізнес                            │
├───────────────┬───────────────┬───────────────┬─────────────────┤
│  Resource     │   Search      │  Crafting     │  Marketplace    │
│  Manager      │   Program     │  Program      │   Program       │
│               │               │               │                 │
│ • Mint/Burn   │ • 60s timer   │ • 4 recipes   │ • List/Buy      │
│ • 6 Token-2022│ • 3 random    │ • Burn res.   │ • Sell/Cancel   │
│   with Meta-  │   resources   │   via CPI     │ • MagicToken    │
│   dataPointer │ • CPI to RM   │ • Mint NFT    │   exchange      │
│ • GameConfig  │               │   via CPI     │ • NFT escrow    │
│ • Player PDA  │               │               │                 │
├───────────────┴───────────────┼───────────────┴─────────────────┤
│        Item NFT               │         MagicToken              │
│  • Metaplex NFT creation      │  • SPL Token-2022               │
│  • ItemMetadata PDA           │  • Marketplace-only minting     │
│  • Burn via Marketplace CPI   │  • CPI verification via sysvar  │
└───────────────────────────────┴─────────────────────────────────┘
```

## Базові ресурси (SPL Token-2022 з MetadataPointer)

| ID | Назва   | Символ  | Decimals | Стандарт                         |
|----|---------|---------|----------|----------------------------------|
| 0  | Дерево  | WOOD    | 0        | SPL Token-2022 + MetadataPointer |
| 1  | Залізо  | IRON    | 0        | SPL Token-2022 + MetadataPointer |
| 2  | Золото  | GOLD    | 0        | SPL Token-2022 + MetadataPointer |
| 3  | Шкіра   | LEATHER | 0        | SPL Token-2022 + MetadataPointer |
| 4  | Камінь  | STONE   | 0        | SPL Token-2022 + MetadataPointer |
| 5  | Алмаз   | DIAMOND | 0        | SPL Token-2022 + MetadataPointer |

Ресурси використовують `decimals = 0`, оскільки є цілими одиницями.

## MagicToken (SPL Token-2022)

| Назва      | Символ | Decimals | Стандарт     |
|------------|--------|----------|--------------|
| MagicToken | MAGIC  | 0        | SPL Token-2022 + MetadataPointer |

MagicToken можна отримати **тільки** через продаж предметів у програмі Marketplace.
Прямий мінтинг через Token Program заборонено (контролюється через CPI verification).

## Крафтові предмети (NFT через Metaplex)

| Предмет             | Тип | Рецепт                              |
|---------------------|-----|-------------------------------------|
| Козацька шабля      | 0   | 3 IRON + 1 WOOD + 1 LEATHER        |
| Посох старійшини    | 1   | 2 WOOD + 1 GOLD + 1 DIAMOND        |
| Броня характерника  | 2   | 4 LEATHER + 2 IRON + 1 GOLD        |
| Бойовий браслет     | 3   | 4 IRON + 2 GOLD + 2 DIAMOND        |

## Програми

### 1. `resource_manager`
- Управління mint/burn ресурсних SPL Token-2022 токенів
- Зберігання `GameConfig` PDA з усіма мінт-адресами та цінами
- Зберігання `Player` PDA з cooldown таймерами
- `update_search_timestamp` — CPI endpoint для Search програми
- Адмін-функції для оновлення цін

### 2. `item_nft`
- Створення NFT через Metaplex Token Metadata стандарт
- Кожен предмет має `ItemMetadata` PDA (item_type, owner, mint)
- NFT authority через PDA `["nft_authority"]`
- Burn доступний тільки через CPI (Marketplace)

### 3. `crafting`
- Виконання рецептів крафтингу (4 типи предметів)
- Burn ресурсів через CPI до `resource_manager`
- Mint NFT через CPI до `item_nft`
- `crafting_authority` PDA для підпису CPI

### 4. `search`
- 60-секундний таймер між пошуками (on-chain через PDA)
- Видає 3 випадкових ресурси за пошук
- Pseudo-randomness: `slot + timestamp + player_key`
- Мінтинг ресурсів через CPI до `resource_manager`
- Оновлення таймстампу через CPI до `resource_manager`

### 5. `marketplace`
- Лістинг NFT на продаж за MagicToken
- Купівля: burn MagicToken від покупця + transfer NFT
- Прямий продаж: burn NFT через CPI до `item_nft` + mint MagicToken
- Escrow PDA для безпечного обміну NFT
- `marketplace_authority` PDA для підпису MagicToken CPI

### 6. `magic_token`
- SPL Token-2022 — валюта маркетплейсу
- Мінтинг виключно через CPI від Marketplace
- Захист через перевірку instruction sysvar (`is_cpi_from_marketplace`)
- `mint_authority` PDA як authority для мінту

## PDA структури

```rust
/// GameConfig PDA: seeds = ["game_config"]
/// Програма: resource_manager
pub struct GameConfig {
    pub admin: Pubkey,              // Адміністратор
    pub resource_mints: [Pubkey; 6], // WOOD, IRON, GOLD, LEATHER, STONE, DIAMOND
    pub magic_token_mint: Pubkey,   // MagicToken mint
    pub item_prices: [u64; 4],      // Ціни 4 крафтових предметів
    pub bump: u8,
}

/// Player PDA: seeds = ["player", owner.key()]
/// Програма: resource_manager
pub struct Player {
    pub owner: Pubkey,
    pub last_search_timestamp: i64, // Он-чейн таймер (60 секунд)
    pub bump: u8,
}

/// ItemMetadata PDA: seeds = ["item_metadata", nft_mint.key()]
/// Програма: item_nft
pub struct ItemMetadata {
    pub item_type: u8,   // 0-3
    pub owner: Pubkey,
    pub mint: Pubkey,
    pub bump: u8,
}

/// Listing PDA: seeds = ["listing", nft_mint.key()]
/// Програма: marketplace
pub struct Listing {
    pub seller: Pubkey,
    pub nft_mint: Pubkey,
    pub price: u64,       // Ціна в MagicToken
    pub item_type: u8,
    pub is_active: bool,
    pub bump: u8,
}

/// MagicConfig PDA: seeds = ["magic_config"]
/// Програма: magic_token
pub struct MagicConfig {
    pub mint: Pubkey,
    pub authority: Pubkey,
    pub marketplace_program: Pubkey, // Авторизований marketplace
    pub bump: u8,
    pub mint_authority_bump: u8,
}
```

## CPI ланцюги

```
Search → resource_manager::update_search_timestamp (оновлення таймера)
Search → resource_manager::mint_resource (мінтинг 3 ресурсів)

Crafting → resource_manager::burn_resource (спалення ресурсів)
Crafting → item_nft::mint_item_nft (створення NFT)

Marketplace → item_nft::burn_item_nft (спалення NFT при продажу)
Marketplace → magic_token::mint_magic_token (мінтинг MagicToken продавцю)
Marketplace → magic_token::burn_magic_token (спалення MagicToken покупця)
```

## Модель безпеки

| Механізм | Деталі |
|----------|--------|
| **PDA Authority** | GameConfig PDA як mint authority для ресурсів |
| **CPI Verification** | MagicToken мінтиться тільки через Marketplace CPI (instruction sysvar) |
| **Owner Verification** | Усі транзакції вимагають підпису власника (`Signer`) |
| **Token-2022** | Ресурси та MagicToken використовують Token-2022 з MetadataPointer |
| **Cooldown Timer** | 60-секундний захист on-chain через PDA `last_search_timestamp` |
| **NFT Burn Control** | NFT спалення тільки через Marketplace CPI |
| **PDA Signers** | `search_authority`, `crafting_authority`, `marketplace_authority` PDA для CPI |

## Встановлення та запуск

### Передумови

```bash
# Rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# Solana CLI
sh -c "$(curl -sSfL https://release.anza.xyz/stable/install)"

# Anchor
cargo install --git https://github.com/coral-xyz/anchor avm --locked
avm install latest
avm use latest

# Залежності
yarn install
```

### Збірка

```bash
anchor build
```

### Тестування

```bash
# Запуск всіх тестів (100% покриття)
anchor test
```

Тести покривають:
- Мінтинг/спалення ресурсів (Token-2022 з MetadataPointer)
- Створення та ініціалізацію Game Config і Player PDA
- Таймер пошуку (60 секунд on-chain)
- Пошук ресурсів з перевіркою кількості (3 ресурси)
- Крафтинг рецептів (4 типи)
- MagicToken — заборона прямого мінтингу
- Маркетплейс (list, buy, cancel, sell)
- PDA authority checks
- Owner verification
- Некоректні параметри (invalid index, wrong mint, unauthorized)

### Деплой на Devnet

```bash
# Налаштуйте Solana CLI на Devnet
solana config set --url devnet

# Створіть гаманець
solana-keygen new

# Поповніть SOL
solana airdrop 2

# Деплой усіх 6 програм
anchor deploy

# Оновіть Program ID після деплою
anchor keys sync

# Створіть ресурсні мінти з MetadataPointer
npx ts-node scripts/create-resource-mints.ts
```

## Program IDs (Devnet)

| Програма          | Program ID                                    |
|-------------------|-----------------------------------------------|
| resource_manager  | `ResM1111111111111111111111111111111111111111` |
| item_nft          | `Item1111111111111111111111111111111111111111` |
| crafting          | `Craf1111111111111111111111111111111111111111` |
| search            | `Srch1111111111111111111111111111111111111111` |
| marketplace       | `Mrkt1111111111111111111111111111111111111111` |
| magic_token       | `Magi1111111111111111111111111111111111111111` |

> **Примітка**: Program ID оновлюються після `anchor deploy`. Виконайте `anchor keys sync` для синхронізації.

## Приклади взаємодії

### Ініціалізація гри (адмін)

```typescript
await resourceManager.methods
  .initializeGame([100, 150, 200, 250].map(p => new BN(p)))
  .accounts({
    gameConfig: gameConfigPda,
    admin: admin.publicKey,
    woodMint, ironMint, goldMint,
    leatherMint, stoneMint, diamondMint,
    magicTokenMint: magicMint,
    systemProgram: SystemProgram.programId,
  })
  .rpc();
```

### Реєстрація гравця

```typescript
await resourceManager.methods
  .initializePlayer()
  .accounts({
    player: playerPda,
    owner: player.publicKey,
    systemProgram: SystemProgram.programId,
  })
  .signers([player])
  .rpc();
```

### Пошук ресурсів

```typescript
// remaining_accounts: [mint_0, ata_0, mint_1, ata_1, ...] для всіх 6 ресурсів
await search.methods
  .searchResources()
  .accounts({
    player: playerPda,
    gameConfig: gameConfigPda,
    owner: player.publicKey,
    searchAuthority: searchAuthorityPda,
    resourceManagerProgram: resourceManager.programId,
    token2022Program: TOKEN_2022_PROGRAM_ID,
  })
  .remainingAccounts(resourceAccountPairs)
  .signers([player])
  .rpc();
```

### Крафтинг предмета

```typescript
// remaining_accounts: ресурсні mint + ata пари для спалення
await crafting.methods
  .craftItem(0) // 0 = Козацька шабля
  .accounts({
    gameConfig: gameConfigPda,
    player: player.publicKey,
    craftingAuthority: craftingAuthorityPda,
    itemMetadata: itemMetadataPda,
    nftMint: nftMintPub,
    nftTokenAccount: nftAta,
    metadataAccount: metadataPda,
    nftAuthority: nftAuthorityPda,
    tokenProgram: TOKEN_PROGRAM_ID,
    token2022Program: TOKEN_2022_PROGRAM_ID,
    associatedTokenProgram: ASSOCIATED_TOKEN_PROGRAM_ID,
    systemProgram: SystemProgram.programId,
    rent: SYSVAR_RENT_PUBKEY,
    metadataProgram: METADATA_PROGRAM_ID,
    itemNftProgram: itemNft.programId,
    resourceManagerProgram: resourceManager.programId,
  })
  .remainingAccounts(resourceBurnAccounts)
  .signers([player])
  .rpc();
```

### Продаж предмета на маркетплейсі

```typescript
await marketplace.methods
  .sellItemToMarketplace()
  .accounts({
    itemMetadata: itemMetadataPda,
    gameConfig: gameConfigPda,
    nftMint: nftMintPub,
    sellerNftAccount: sellerNftAta,
    sellerMagicAccount: sellerMagicAta,
    magicMint: magicMint,
    magicConfig: magicConfigPda,
    magicMintAuthority: magicMintAuthorityPda,
    marketplaceAuthority: marketplaceAuthorityPda,
    instructionSysvar: SYSVAR_INSTRUCTIONS_PUBKEY,
    seller: seller.publicKey,
    tokenProgram: TOKEN_2022_PROGRAM_ID,
    nftTokenProgram: TOKEN_PROGRAM_ID,
    itemNftProgram: itemNft.programId,
    magicTokenProgram: magicTokenProgram.programId,
    magicTokenProgramToken: TOKEN_2022_PROGRAM_ID,
  })
  .signers([seller])
  .rpc();
```

## Структура проекту

```
kozak-business/
├── Anchor.toml                          # Anchor конфігурація
├── Cargo.toml                           # Workspace Cargo
├── package.json                         # Node.js залежності
├── tsconfig.json                        # TypeScript конфігурація
├── programs/
│   ├── resource_manager/
│   │   ├── Cargo.toml
│   │   └── src/lib.rs                   # Керування ресурсами (Token-2022)
│   ├── magic_token/
│   │   ├── Cargo.toml
│   │   └── src/lib.rs                   # Валюта маркетплейсу (Token-2022)
│   ├── item_nft/
│   │   ├── Cargo.toml
│   │   └── src/lib.rs                   # NFT предметів (Metaplex)
│   ├── crafting/
│   │   ├── Cargo.toml
│   │   └── src/lib.rs                   # Крафтинг (CPI до RM + NFT)
│   ├── search/
│   │   ├── Cargo.toml
│   │   └── src/lib.rs                   # Пошук ресурсів (CPI до RM)
│   └── marketplace/
│       ├── Cargo.toml
│       └── src/lib.rs                   # Маркетплейс (CPI до NFT + Magic)
├── scripts/
│   └── create-resource-mints.ts         # Створення мінтів з MetadataPointer
├── tests/
│   └── kozak-business.ts               # Повний тестовий набір
└── README.md                            # Документація
```

## Технічний стек

- **Мова**: Rust
- **Фреймворк**: Anchor Framework 0.30.1
- **Мережа**: Solana Devnet
- **Токени**: SPL Token-2022 з MetadataPointer
- **NFT**: Metaplex Token Metadata
- **Тести**: TypeScript (Mocha + Chai)
- **Скрипти**: TypeScript (@coral-xyz/anchor)
