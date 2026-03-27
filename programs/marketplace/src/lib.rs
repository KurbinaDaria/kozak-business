use anchor_lang::prelude::*;
use anchor_spl::token::{self as spl_token, Token, Transfer as TokenTransfer};
use anchor_spl::token::{Mint as TokenMint, TokenAccount as SplTokenAccount};
use anchor_spl::token_2022::Token2022;
use anchor_spl::token_interface::{Mint as InterfaceMint, TokenAccount as InterfaceTokenAccount};
use anchor_spl::associated_token::AssociatedToken;

declare_id!("Mrkt1111111111111111111111111111111111111111");

/// Marketplace Program
///
/// Enables trading of item NFTs for MagicToken (SPL Token-2022).
/// - Players can list NFTs for sale at a custom price
/// - Buyers pay MagicToken (burned) and receive the NFT
/// - Players can sell items directly: NFT is burned, MagicToken is minted
/// - MagicToken minting is triggered via CPI to magic_token program
///
/// Note: NFTs use standard SPL Token program (via item_nft / Metaplex).
///       MagicToken uses SPL Token-2022.
#[program]
pub mod marketplace {
    use super::*;

    /// Lists an item NFT for sale on the marketplace.
    /// Transfers the NFT to the marketplace escrow PDA.
    /// Requires seller signature.
    pub fn list_item(
        ctx: Context<ListItem>,
        price: u64,
    ) -> Result<()> {
        require!(price > 0, MarketError::InvalidPrice);

        // Transfer NFT to escrow (standard SPL Token)
        spl_token::transfer(
            CpiContext::new(
                ctx.accounts.token_program.to_account_info(),
                TokenTransfer {
                    from: ctx.accounts.seller_nft_account.to_account_info(),
                    to: ctx.accounts.escrow_nft_account.to_account_info(),
                    authority: ctx.accounts.seller.to_account_info(),
                },
            ),
            1,
        )?;

        // Create listing PDA
        let listing = &mut ctx.accounts.listing;
        listing.seller = ctx.accounts.seller.key();
        listing.nft_mint = ctx.accounts.nft_mint.key();
        listing.price = price;
        listing.item_type = ctx.accounts.item_metadata.item_type;
        listing.is_active = true;
        listing.bump = ctx.bumps.listing;

        msg!("Item listed for {} MagicToken", price);
        Ok(())
    }

    /// Buys a listed item from the marketplace.
    /// Burns MagicToken from the buyer and transfers the NFT.
    /// Mints MagicToken reward to the seller via CPI.
    pub fn buy_item(ctx: Context<BuyItem>) -> Result<()> {
        let listing = &ctx.accounts.listing;
        require!(listing.is_active, MarketError::ListingNotActive);

        let price = listing.price;

        // Burn MagicToken from buyer via CPI to magic_token program
        let burn_accounts = magic_token::cpi::accounts::BurnMagicToken {
            magic_mint: ctx.accounts.magic_mint.to_account_info(),
            magic_config: ctx.accounts.magic_config.to_account_info(),
            holder_token_account: ctx.accounts.buyer_magic_account.to_account_info(),
            holder: ctx.accounts.buyer.to_account_info(),
            token_program: ctx.accounts.token_2022_program.to_account_info(),
        };

        magic_token::cpi::burn_magic_token(
            CpiContext::new(
                ctx.accounts.magic_token_program.to_account_info(),
                burn_accounts,
            ),
            price,
        )?;

        // Transfer NFT from escrow to buyer (standard SPL Token)
        let listing_seeds = &[
            b"listing".as_ref(),
            listing.nft_mint.as_ref(),
            &[listing.bump],
        ];
        let signer_seeds = &[&listing_seeds[..]];

        spl_token::transfer(
            CpiContext::new_with_signer(
                ctx.accounts.token_program.to_account_info(),
                TokenTransfer {
                    from: ctx.accounts.escrow_nft_account.to_account_info(),
                    to: ctx.accounts.buyer_nft_account.to_account_info(),
                    authority: ctx.accounts.listing.to_account_info(),
                },
                signer_seeds,
            ),
            1,
        )?;

        // Mint MagicToken reward to seller via CPI
        let marketplace_seeds = &[
            b"marketplace_authority".as_ref(),
            &[ctx.bumps.marketplace_authority],
        ];
        let marketplace_signer = &[&marketplace_seeds[..]];

        let mint_accounts = magic_token::cpi::accounts::MintMagicToken {
            magic_config: ctx.accounts.magic_config.to_account_info(),
            magic_mint: ctx.accounts.magic_mint.to_account_info(),
            recipient_token_account: ctx.accounts.seller_magic_account.to_account_info(),
            mint_authority: ctx.accounts.magic_mint_authority.to_account_info(),
            marketplace_signer: ctx.accounts.marketplace_authority.to_account_info(),
            token_program: ctx.accounts.token_2022_program.to_account_info(),
        };

        magic_token::cpi::mint_magic_token(
            CpiContext::new_with_signer(
                ctx.accounts.magic_token_program.to_account_info(),
                mint_accounts,
                marketplace_signer,
            ),
            price,
        )?;

        // Deactivate listing
        let listing = &mut ctx.accounts.listing;
        listing.is_active = false;

        msg!("Item purchased for {} MagicToken", price);
        Ok(())
    }

    /// Cancels a listing and returns the NFT to the seller.
    /// Only the original seller can cancel their listing.
    pub fn cancel_listing(ctx: Context<CancelListing>) -> Result<()> {
        let listing = &ctx.accounts.listing;
        require!(listing.is_active, MarketError::ListingNotActive);
        require!(
            listing.seller == ctx.accounts.seller.key(),
            MarketError::NotSeller
        );

        let listing_seeds = &[
            b"listing".as_ref(),
            listing.nft_mint.as_ref(),
            &[listing.bump],
        ];
        let signer_seeds = &[&listing_seeds[..]];

        // Return NFT to seller (standard SPL Token)
        spl_token::transfer(
            CpiContext::new_with_signer(
                ctx.accounts.token_program.to_account_info(),
                TokenTransfer {
                    from: ctx.accounts.escrow_nft_account.to_account_info(),
                    to: ctx.accounts.seller_nft_account.to_account_info(),
                    authority: ctx.accounts.listing.to_account_info(),
                },
                signer_seeds,
            ),
            1,
        )?;

        let listing = &mut ctx.accounts.listing;
        listing.is_active = false;

        msg!("Listing cancelled");
        Ok(())
    }

    /// Sells an item directly to the marketplace.
    /// Burns the NFT via CPI to item_nft and mints MagicToken
    /// to the seller based on the game config item_prices.
    pub fn sell_item_to_marketplace(
        ctx: Context<SellToMarketplace>,
    ) -> Result<()> {
        let item_type = ctx.accounts.item_metadata.item_type;
        require!(
            (item_type as usize) < 4,
            MarketError::InvalidItemType
        );
        let price = ctx.accounts.game_config.item_prices[item_type as usize];

        // Burn the NFT via CPI to item_nft program (standard SPL Token)
        let burn_accounts = item_nft::cpi::accounts::BurnItemNft {
            item_metadata: ctx.accounts.item_metadata.to_account_info(),
            nft_mint: ctx.accounts.nft_mint.to_account_info(),
            nft_token_account: ctx.accounts.seller_nft_account.to_account_info(),
            owner: ctx.accounts.seller.to_account_info(),
            token_program: ctx.accounts.token_program.to_account_info(),
        };

        item_nft::cpi::burn_item_nft(
            CpiContext::new(
                ctx.accounts.item_nft_program.to_account_info(),
                burn_accounts,
            ),
        )?;

        // Mint MagicToken to seller via CPI to magic_token program (Token-2022)
        let marketplace_seeds = &[
            b"marketplace_authority".as_ref(),
            &[ctx.bumps.marketplace_authority],
        ];
        let marketplace_signer = &[&marketplace_seeds[..]];

        let mint_accounts = magic_token::cpi::accounts::MintMagicToken {
            magic_config: ctx.accounts.magic_config.to_account_info(),
            magic_mint: ctx.accounts.magic_mint.to_account_info(),
            recipient_token_account: ctx.accounts.seller_magic_account.to_account_info(),
            mint_authority: ctx.accounts.magic_mint_authority.to_account_info(),
            marketplace_signer: ctx.accounts.marketplace_authority.to_account_info(),
            token_program: ctx.accounts.token_2022_program.to_account_info(),
        };

        magic_token::cpi::mint_magic_token(
            CpiContext::new_with_signer(
                ctx.accounts.magic_token_program.to_account_info(),
                mint_accounts,
                marketplace_signer,
            ),
            price,
        )?;

        msg!("Item sold to marketplace for {} MagicToken", price);
        Ok(())
    }
}

// ===== Accounts =====

#[derive(Accounts)]
pub struct ListItem<'info> {
    #[account(
        init,
        payer = seller,
        space = 8 + Listing::INIT_SPACE,
        seeds = [b"listing", nft_mint.key().as_ref()],
        bump
    )]
    pub listing: Account<'info, Listing>,

    /// Item metadata PDA (owned by item_nft program)
    #[account(
        seeds = [b"item_metadata", nft_mint.key().as_ref()],
        bump = item_metadata.bump,
        seeds::program = item_nft::ID
    )]
    pub item_metadata: Account<'info, item_nft::ItemMetadata>,

    /// NFT mint (standard SPL Token)
    pub nft_mint: Account<'info, TokenMint>,

    /// Seller's NFT token account (must hold exactly 1 NFT)
    #[account(
        mut,
        constraint = seller_nft_account.amount == 1 @ MarketError::NoNftInAccount
    )]
    pub seller_nft_account: Account<'info, SplTokenAccount>,

    /// Escrow account to hold the NFT during listing
    #[account(mut)]
    pub escrow_nft_account: Account<'info, SplTokenAccount>,

    /// Seller must sign to authorize NFT transfer
    #[account(mut)]
    pub seller: Signer<'info>,

    /// Standard SPL Token program (for NFT operations)
    pub token_program: Program<'info, Token>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
    pub rent: Sysvar<'info, Rent>,
}

#[derive(Accounts)]
pub struct BuyItem<'info> {
    #[account(
        mut,
        seeds = [b"listing", listing.nft_mint.as_ref()],
        bump = listing.bump
    )]
    pub listing: Account<'info, Listing>,

    /// NFT mint (standard SPL Token)
    pub nft_mint: Account<'info, TokenMint>,

    /// Escrow NFT account holding the listed NFT
    #[account(mut)]
    pub escrow_nft_account: Account<'info, SplTokenAccount>,

    /// Buyer's NFT token account
    #[account(mut)]
    pub buyer_nft_account: Account<'info, SplTokenAccount>,

    /// Buyer's MagicToken account (Token-2022, burned from here)
    #[account(mut)]
    pub buyer_magic_account: InterfaceAccount<'info, InterfaceTokenAccount>,

    /// Seller's MagicToken account (Token-2022, minted to here)
    #[account(mut)]
    pub seller_magic_account: InterfaceAccount<'info, InterfaceTokenAccount>,

    /// MagicToken mint (Token-2022)
    #[account(mut)]
    pub magic_mint: InterfaceAccount<'info, InterfaceMint>,

    /// CHECK: MagicToken config PDA (owned by magic_token program)
    pub magic_config: AccountInfo<'info>,

    /// CHECK: MagicToken mint authority PDA
    pub magic_mint_authority: AccountInfo<'info>,

    /// CHECK: Marketplace PDA authority for signing CPI calls
    #[account(
        seeds = [b"marketplace_authority"],
        bump
    )]
    pub marketplace_authority: AccountInfo<'info>,

    /// Buyer must sign to authorize MagicToken burn
    #[account(mut)]
    pub buyer: Signer<'info>,

    /// Standard SPL Token program (for NFT transfer)
    pub token_program: Program<'info, Token>,

    /// Token-2022 program (for MagicToken operations)
    pub token_2022_program: Program<'info, Token2022>,

    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
    pub rent: Sysvar<'info, Rent>,

    /// CHECK: MagicToken program for CPI
    #[account(address = magic_token::ID)]
    pub magic_token_program: AccountInfo<'info>,
}

#[derive(Accounts)]
pub struct CancelListing<'info> {
    #[account(
        mut,
        seeds = [b"listing", listing.nft_mint.as_ref()],
        bump = listing.bump
    )]
    pub listing: Account<'info, Listing>,

    /// Escrow NFT account
    #[account(mut)]
    pub escrow_nft_account: Account<'info, SplTokenAccount>,

    /// Seller's NFT token account (NFT returned here)
    #[account(mut)]
    pub seller_nft_account: Account<'info, SplTokenAccount>,

    /// Only seller can cancel their listing
    pub seller: Signer<'info>,

    /// Standard SPL Token program (for NFT transfer)
    pub token_program: Program<'info, Token>,
}

#[derive(Accounts)]
pub struct SellToMarketplace<'info> {
    /// Item metadata PDA (closed after burn via item_nft CPI)
    #[account(
        mut,
        seeds = [b"item_metadata", nft_mint.key().as_ref()],
        bump = item_metadata.bump,
        seeds::program = item_nft::ID
    )]
    pub item_metadata: Account<'info, item_nft::ItemMetadata>,

    /// Game configuration for item prices (owned by resource_manager)
    #[account(
        seeds = [b"game_config"],
        bump = game_config.bump,
        seeds::program = resource_manager::ID
    )]
    pub game_config: Account<'info, resource_manager::GameConfig>,

    /// NFT mint to burn (standard SPL Token)
    #[account(mut)]
    pub nft_mint: Account<'info, TokenMint>,

    /// Seller's NFT account (must hold 1 NFT)
    #[account(
        mut,
        constraint = seller_nft_account.amount == 1 @ MarketError::NoNftInAccount
    )]
    pub seller_nft_account: Account<'info, SplTokenAccount>,

    /// Seller's MagicToken account (Token-2022, receives minted tokens)
    #[account(mut)]
    pub seller_magic_account: InterfaceAccount<'info, InterfaceTokenAccount>,

    /// MagicToken mint (Token-2022)
    #[account(mut)]
    pub magic_mint: InterfaceAccount<'info, InterfaceMint>,

    /// CHECK: MagicToken config PDA
    pub magic_config: AccountInfo<'info>,

    /// CHECK: MagicToken mint authority PDA
    pub magic_mint_authority: AccountInfo<'info>,

    /// CHECK: Marketplace PDA authority for signing CPI
    #[account(
        seeds = [b"marketplace_authority"],
        bump
    )]
    pub marketplace_authority: AccountInfo<'info>,

    /// Seller must sign to authorize NFT burn
    #[account(mut)]
    pub seller: Signer<'info>,

    /// Standard SPL Token program (for NFT burn via item_nft)
    pub token_program: Program<'info, Token>,

    /// Token-2022 program (for MagicToken operations)
    pub token_2022_program: Program<'info, Token2022>,

    /// CHECK: Item NFT program for CPI burn
    #[account(address = item_nft::ID)]
    pub item_nft_program: AccountInfo<'info>,

    /// CHECK: MagicToken program for CPI mint
    #[account(address = magic_token::ID)]
    pub magic_token_program: AccountInfo<'info>,
}

// ===== State =====

/// NFT marketplace listing.
/// Seeds: ["listing", nft_mint.key()]
#[account]
#[derive(InitSpace)]
pub struct Listing {
    /// Seller's public key
    pub seller: Pubkey,
    /// NFT mint address
    pub nft_mint: Pubkey,
    /// Price in MagicToken
    pub price: u64,
    /// Item type (0-3)
    pub item_type: u8,
    /// Whether the listing is currently active
    pub is_active: bool,
    /// PDA bump
    pub bump: u8,
}

// ===== Errors =====

#[error_code]
pub enum MarketError {
    #[msg("Invalid price. Must be greater than 0.")]
    InvalidPrice,
    #[msg("Listing is not active.")]
    ListingNotActive,
    #[msg("Only the seller can cancel a listing.")]
    NotSeller,
    #[msg("No NFT found in the token account.")]
    NoNftInAccount,
    #[msg("Insufficient MagicToken balance.")]
    InsufficientBalance,
    #[msg("Invalid item type.")]
    InvalidItemType,
}
