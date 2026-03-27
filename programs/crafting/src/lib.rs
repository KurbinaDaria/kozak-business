use anchor_lang::prelude::*;
use anchor_spl::token_2022::Token2022;
use anchor_spl::token::{Token, Mint, TokenAccount};
use anchor_spl::associated_token::AssociatedToken;

declare_id!("Craf1111111111111111111111111111111111111111");

/// Crafting Program
///
/// Executes crafting recipes by burning required resources via CPI
/// to resource_manager and minting item NFTs via CPI to item_nft.
///
/// Recipes:
/// - Козацька шабля (type 0): 3 IRON + 1 WOOD + 1 LEATHER
/// - Посох старійшини (type 1): 2 WOOD + 1 GOLD + 1 DIAMOND
/// - Броня характерника (type 2): 4 LEATHER + 2 IRON + 1 GOLD
/// - Бойовий браслет (type 3): 4 IRON + 2 GOLD + 2 DIAMOND
#[program]
pub mod crafting {
    use super::*;

    /// Crafts an item by burning required resources and minting an NFT.
    ///
    /// Flow:
    /// 1. Validate item_type (0-3)
    /// 2. Burn each resource via CPI to resource_manager
    /// 3. Mint NFT via CPI to item_nft program
    pub fn craft_item(
        ctx: Context<CraftItem>,
        item_type: u8,
    ) -> Result<()> {
        require!(item_type < 4, CraftError::InvalidItemType);

        let recipe = get_recipe(item_type);
        let crafting_seeds = &[
            b"crafting_authority".as_ref(),
            &[ctx.bumps.crafting_authority],
        ];
        let signer_seeds = &[&crafting_seeds[..]];

        // Burn each required resource via CPI to resource_manager
        // Resources: 0=WOOD, 1=IRON, 2=GOLD, 3=LEATHER, 4=STONE, 5=DIAMOND
        for (resource_idx, amount) in recipe.iter().enumerate() {
            if *amount > 0 {
                // remaining_accounts: [mint_0, ata_0, mint_1, ata_1, ...]
                let resource_mint = &ctx.remaining_accounts[resource_idx * 2];
                let token_account = &ctx.remaining_accounts[resource_idx * 2 + 1];

                let burn_ctx = CpiContext::new(
                    ctx.accounts.resource_manager_program.to_account_info(),
                    resource_manager::cpi::accounts::BurnResource {
                        game_config: ctx.accounts.game_config.to_account_info(),
                        resource_mint: resource_mint.clone(),
                        player_token_account: token_account.clone(),
                        player_authority: ctx.accounts.player.to_account_info(),
                        token_program: ctx.accounts.token_2022_program.to_account_info(),
                    },
                );

                resource_manager::cpi::burn_resource(
                    burn_ctx,
                    resource_idx as u8,
                    *amount,
                )?;
            }
        }

        // Mint the item NFT via CPI to item_nft program
        let (name, symbol, uri) = get_item_metadata(item_type);

        let nft_cpi_accounts = item_nft::cpi::accounts::MintItemNft {
            item_metadata: ctx.accounts.item_metadata.to_account_info(),
            nft_mint: ctx.accounts.nft_mint.to_account_info(),
            nft_token_account: ctx.accounts.nft_token_account.to_account_info(),
            metadata_account: ctx.accounts.metadata_account.to_account_info(),
            nft_authority: ctx.accounts.nft_authority.to_account_info(),
            owner: ctx.accounts.player.to_account_info(),
            payer: ctx.accounts.player.to_account_info(),
            crafting_signer: ctx.accounts.crafting_authority.to_account_info(),
            token_program: ctx.accounts.token_program.to_account_info(),
            associated_token_program: ctx.accounts.associated_token_program.to_account_info(),
            system_program: ctx.accounts.system_program.to_account_info(),
            rent: ctx.accounts.rent.to_account_info(),
            metadata_program: ctx.accounts.metadata_program.to_account_info(),
        };

        item_nft::cpi::mint_item_nft(
            CpiContext::new_with_signer(
                ctx.accounts.item_nft_program.to_account_info(),
                nft_cpi_accounts,
                signer_seeds,
            ),
            item_type,
            name,
            symbol,
            uri,
        )?;

        msg!("Crafted item type {} successfully!", item_type);
        Ok(())
    }
}

/// Returns the resource recipe for a given item type.
/// Array indices: [WOOD, IRON, GOLD, LEATHER, STONE, DIAMOND]
fn get_recipe(item_type: u8) -> [u64; 6] {
    match item_type {
        // Козацька шабля: 3 IRON + 1 WOOD + 1 LEATHER
        0 => [1, 3, 0, 1, 0, 0],
        // Посох старійшини: 2 WOOD + 1 GOLD + 1 DIAMOND
        1 => [2, 0, 1, 0, 0, 1],
        // Броня характерника: 4 LEATHER + 2 IRON + 1 GOLD
        2 => [0, 2, 1, 4, 0, 0],
        // Бойовий браслет: 4 IRON + 2 GOLD + 2 DIAMOND
        3 => [0, 4, 2, 0, 0, 2],
        _ => [0; 6],
    }
}

/// Returns (name, symbol, uri) metadata for each craftable item type.
fn get_item_metadata(item_type: u8) -> (String, String, String) {
    match item_type {
        0 => (
            "Козацька шабля".to_string(),
            "SHABLIA".to_string(),
            "https://kozak.business/metadata/shablia.json".to_string(),
        ),
        1 => (
            "Посох старійшини".to_string(),
            "POSOKH".to_string(),
            "https://kozak.business/metadata/posokh.json".to_string(),
        ),
        2 => (
            "Броня характерника".to_string(),
            "BRONIA".to_string(),
            "https://kozak.business/metadata/bronia.json".to_string(),
        ),
        3 => (
            "Бойовий браслет".to_string(),
            "BRASLET".to_string(),
            "https://kozak.business/metadata/braslet.json".to_string(),
        ),
        _ => (String::new(), String::new(), String::new()),
    }
}

// ===== Accounts =====

#[derive(Accounts)]
#[instruction(item_type: u8)]
pub struct CraftItem<'info> {
    /// Game configuration with resource mints (owned by resource_manager)
    #[account(
        seeds = [b"game_config"],
        bump = game_config.bump,
        seeds::program = resource_manager::ID
    )]
    pub game_config: Account<'info, resource_manager::GameConfig>,

    /// Player must sign to authorize resource burning
    #[account(mut)]
    pub player: Signer<'info>,

    /// CHECK: Crafting PDA authority for CPI calls
    #[account(
        seeds = [b"crafting_authority"],
        bump
    )]
    pub crafting_authority: AccountInfo<'info>,

    // --- NFT-related accounts ---

    /// CHECK: Item metadata PDA (initialized by item_nft program)
    #[account(mut)]
    pub item_metadata: AccountInfo<'info>,

    /// NFT mint for the new item (must have supply=0 and decimals=0)
    #[account(mut)]
    pub nft_mint: Account<'info, Mint>,

    /// Player's NFT token account
    #[account(mut)]
    pub nft_token_account: Account<'info, TokenAccount>,

    /// CHECK: Metaplex metadata account (derived from mint)
    #[account(mut)]
    pub metadata_account: AccountInfo<'info>,

    /// CHECK: NFT authority PDA from item_nft program
    pub nft_authority: AccountInfo<'info>,

    // --- Programs ---

    pub token_program: Program<'info, Token>,
    pub token_2022_program: Program<'info, Token2022>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
    pub rent: Sysvar<'info, Rent>,

    /// CHECK: Metaplex Token Metadata program
    pub metadata_program: AccountInfo<'info>,

    /// CHECK: Item NFT program for CPI
    #[account(address = item_nft::ID)]
    pub item_nft_program: AccountInfo<'info>,

    /// CHECK: Resource Manager program for CPI burns
    #[account(address = resource_manager::ID)]
    pub resource_manager_program: AccountInfo<'info>,

    // remaining_accounts: resource mint + token account pairs for burning
    // Format: [wood_mint, wood_ata, iron_mint, iron_ata, gold_mint, gold_ata,
    //          leather_mint, leather_ata, stone_mint, stone_ata, diamond_mint, diamond_ata]
}

// ===== Errors =====

#[error_code]
pub enum CraftError {
    #[msg("Invalid item type. Must be 0-3.")]
    InvalidItemType,
    #[msg("Insufficient resources for crafting this item.")]
    InsufficientResources,
}
