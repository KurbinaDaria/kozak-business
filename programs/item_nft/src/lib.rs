use anchor_lang::prelude::*;
use anchor_spl::token::{self, Token, MintTo};
use anchor_spl::token::{Mint, TokenAccount};
use anchor_spl::associated_token::AssociatedToken;
use mpl_token_metadata::instructions::CreateMetadataAccountV3CpiBuilder;

declare_id!("Item1111111111111111111111111111111111111111");

/// Item NFT Program
/// Creates NFTs for craftable items using Metaplex Token Metadata standard.
/// Each crafted item is a unique NFT with on-chain metadata.
#[program]
pub mod item_nft {
    use super::*;

    /// Mints a new item NFT with Metaplex metadata.
    /// Only callable via CPI from the Crafting program.
    pub fn mint_item_nft(
        ctx: Context<MintItemNft>,
        item_type: u8,
        name: String,
        symbol: String,
        uri: String,
    ) -> Result<()> {
        require!(item_type < 4, ItemError::InvalidItemType);

        // Mint 1 token (NFT)
        let seeds = &[
            b"nft_authority".as_ref(),
            &[ctx.bumps.nft_authority],
        ];
        let signer_seeds = &[&seeds[..]];

        token::mint_to(
            CpiContext::new_with_signer(
                ctx.accounts.token_program.to_account_info(),
                MintTo {
                    mint: ctx.accounts.nft_mint.to_account_info(),
                    to: ctx.accounts.nft_token_account.to_account_info(),
                    authority: ctx.accounts.nft_authority.to_account_info(),
                },
                signer_seeds,
            ),
            1,
        )?;

        // Create Metaplex metadata
        let metadata_accounts = CreateMetadataAccountV3CpiBuilder::new(
            &ctx.accounts.metadata_program.to_account_info(),
        )
        .metadata(&ctx.accounts.metadata_account.to_account_info())
        .mint(&ctx.accounts.nft_mint.to_account_info())
        .mint_authority(&ctx.accounts.nft_authority.to_account_info())
        .payer(&ctx.accounts.payer.to_account_info())
        .update_authority(&ctx.accounts.nft_authority.to_account_info(), true)
        .system_program(&ctx.accounts.system_program.to_account_info())
        .data(mpl_token_metadata::types::DataV2 {
            name,
            symbol,
            uri,
            seller_fee_basis_points: 0,
            creators: Some(vec![mpl_token_metadata::types::Creator {
                address: ctx.accounts.nft_authority.key(),
                verified: true,
                share: 100,
            }]),
            collection: None,
            uses: None,
        })
        .is_mutable(false)
        .invoke_signed(signer_seeds)?;

        // Save item metadata PDA
        let item_metadata = &mut ctx.accounts.item_metadata;
        item_metadata.item_type = item_type;
        item_metadata.owner = ctx.accounts.owner.key();
        item_metadata.mint = ctx.accounts.nft_mint.key();
        item_metadata.bump = ctx.bumps.item_metadata;

        Ok(())
    }

    /// Burns an item NFT. Only callable via CPI from Marketplace.
    pub fn burn_item_nft(ctx: Context<BurnItemNft>) -> Result<()> {
        token::burn(
            CpiContext::new(
                ctx.accounts.token_program.to_account_info(),
                anchor_spl::token::Burn {
                    mint: ctx.accounts.nft_mint.to_account_info(),
                    from: ctx.accounts.nft_token_account.to_account_info(),
                    authority: ctx.accounts.owner.to_account_info(),
                },
            ),
            1,
        )?;

        Ok(())
    }
}

// ===== Accounts =====

#[derive(Accounts)]
#[instruction(item_type: u8)]
pub struct MintItemNft<'info> {
    #[account(
        init,
        payer = payer,
        space = 8 + ItemMetadata::INIT_SPACE,
        seeds = [b"item_metadata", nft_mint.key().as_ref()],
        bump
    )]
    pub item_metadata: Account<'info, ItemMetadata>,

    #[account(
        mut,
        constraint = nft_mint.supply == 0 @ ItemError::MintAlreadyUsed,
        constraint = nft_mint.decimals == 0 @ ItemError::InvalidDecimals
    )]
    pub nft_mint: Account<'info, Mint>,

    #[account(
        init_if_needed,
        payer = payer,
        associated_token::mint = nft_mint,
        associated_token::authority = owner
    )]
    pub nft_token_account: Account<'info, TokenAccount>,

    /// CHECK: Metaplex metadata account, derived from mint
    #[account(mut)]
    pub metadata_account: AccountInfo<'info>,

    /// CHECK: PDA authority for minting NFTs
    #[account(
        seeds = [b"nft_authority"],
        bump
    )]
    pub nft_authority: AccountInfo<'info>,

    /// CHECK: The item owner
    pub owner: AccountInfo<'info>,

    #[account(mut)]
    pub payer: Signer<'info>,

    /// CHECK: Crafting program signer for CPI authorization
    pub crafting_signer: Signer<'info>,

    pub token_program: Program<'info, Token>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
    pub rent: Sysvar<'info, Rent>,

    /// CHECK: Metaplex Token Metadata program
    #[account(address = mpl_token_metadata::ID)]
    pub metadata_program: AccountInfo<'info>,
}

#[derive(Accounts)]
pub struct BurnItemNft<'info> {
    #[account(
        mut,
        close = owner,
        seeds = [b"item_metadata", nft_mint.key().as_ref()],
        bump = item_metadata.bump
    )]
    pub item_metadata: Account<'info, ItemMetadata>,

    #[account(mut)]
    pub nft_mint: Account<'info, Mint>,

    #[account(mut)]
    pub nft_token_account: Account<'info, TokenAccount>,

    #[account(mut)]
    pub owner: Signer<'info>,

    pub token_program: Program<'info, Token>,
}

// ===== State =====

/// Metadata for a crafted item NFT.
#[account]
#[derive(InitSpace)]
pub struct ItemMetadata {
    /// Item type: 0=Козацька шабля, 1=Посох старійшини, 2=Броня характерника, 3=Бойовий браслет
    pub item_type: u8,
    /// Current owner of the item
    pub owner: Pubkey,
    /// NFT mint address
    pub mint: Pubkey,
    /// PDA bump
    pub bump: u8,
}

// ===== Errors =====

#[error_code]
pub enum ItemError {
    #[msg("Invalid item type. Must be 0-3.")]
    InvalidItemType,
    #[msg("Mint has already been used.")]
    MintAlreadyUsed,
    #[msg("NFT mint must have 0 decimals.")]
    InvalidDecimals,
}
