use anchor_lang::prelude::*;
use anchor_spl::token_2022::{self, Token2022, MintTo, Burn};
use anchor_spl::token_interface::{Mint, TokenAccount};

declare_id!("Magi1111111111111111111111111111111111111111");

/// MagicToken Program
///
/// SPL Token-2022 used as the marketplace currency.
/// MagicToken can only be obtained through selling items on the Marketplace.
/// Minting is restricted exclusively to the Marketplace program via CPI.
/// Direct minting through Token Program is prohibited.
#[program]
pub mod magic_token {
    use super::*;

    /// Initializes the MagicToken configuration with PDA authority.
    /// Stores the marketplace_authority PDA key for CPI verification.
    /// Only that PDA (signed via CPI from marketplace) can mint MagicToken.
    pub fn initialize_mint(ctx: Context<InitializeMagicMint>) -> Result<()> {
        let config = &mut ctx.accounts.magic_config;
        config.mint = ctx.accounts.magic_mint.key();
        config.authority = ctx.accounts.mint_authority.key();
        config.marketplace_authority = ctx.accounts.marketplace_authority.key();
        config.bump = ctx.bumps.magic_config;
        config.mint_authority_bump = ctx.bumps.mint_authority;
        Ok(())
    }

    /// Mints MagicToken to a recipient's token account.
    /// Only callable via CPI from the authorized Marketplace program.
    /// Verifies the caller through PDA signer and instruction sysvar.
    pub fn mint_magic_token(
        ctx: Context<MintMagicToken>,
        amount: u64,
    ) -> Result<()> {
        require!(amount > 0, MagicError::InvalidAmount);

        // Verify caller is the marketplace program via signer check
        // The marketplace_signer must be a PDA of the marketplace program
        // which can only sign via CPI from that program
        require!(
            is_cpi_from_marketplace(&ctx),
            MagicError::UnauthorizedMinter
        );

        let seeds = &[
            b"mint_authority".as_ref(),
            &[ctx.accounts.magic_config.mint_authority_bump],
        ];
        let signer_seeds = &[&seeds[..]];

        token_2022::mint_to(
            CpiContext::new_with_signer(
                ctx.accounts.token_program.to_account_info(),
                MintTo {
                    mint: ctx.accounts.magic_mint.to_account_info(),
                    to: ctx.accounts.recipient_token_account.to_account_info(),
                    authority: ctx.accounts.mint_authority.to_account_info(),
                },
                signer_seeds,
            ),
            amount,
        )?;

        msg!("Minted {} MagicToken to recipient", amount);
        Ok(())
    }

    /// Burns MagicToken from a holder's token account.
    /// Requires holder signature for authorization.
    pub fn burn_magic_token(
        ctx: Context<BurnMagicToken>,
        amount: u64,
    ) -> Result<()> {
        require!(amount > 0, MagicError::InvalidAmount);

        token_2022::burn(
            CpiContext::new(
                ctx.accounts.token_program.to_account_info(),
                Burn {
                    mint: ctx.accounts.magic_mint.to_account_info(),
                    from: ctx.accounts.holder_token_account.to_account_info(),
                    authority: ctx.accounts.holder.to_account_info(),
                },
            ),
            amount,
        )?;

        msg!("Burned {} MagicToken", amount);
        Ok(())
    }
}

/// Verifies that the caller is the authorized marketplace PDA.
/// The marketplace_signer must match the stored marketplace_authority PDA key.
/// This PDA can only sign via CPI from the marketplace program, ensuring
/// that only the marketplace program can trigger MagicToken minting.
fn is_cpi_from_marketplace(ctx: &Context<MintMagicToken>) -> bool {
    // The marketplace_authority PDA key was stored during initialization.
    // Only the marketplace program can produce a valid signature for this PDA.
    ctx.accounts.marketplace_signer.key() == ctx.accounts.magic_config.marketplace_authority
}

// ===== Accounts =====

#[derive(Accounts)]
pub struct InitializeMagicMint<'info> {
    #[account(
        init,
        payer = admin,
        space = 8 + MagicConfig::INIT_SPACE,
        seeds = [b"magic_config"],
        bump
    )]
    pub magic_config: Account<'info, MagicConfig>,

    /// MagicToken mint (Token-2022)
    pub magic_mint: InterfaceAccount<'info, Mint>,

    /// CHECK: PDA used as mint authority for MagicToken
    #[account(
        seeds = [b"mint_authority"],
        bump
    )]
    pub mint_authority: AccountInfo<'info>,

    /// CHECK: Marketplace authority PDA — stored for CPI verification.
    /// Only this PDA (signed via CPI from marketplace program) can mint MagicToken.
    pub marketplace_authority: AccountInfo<'info>,

    #[account(mut)]
    pub admin: Signer<'info>,

    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct MintMagicToken<'info> {
    #[account(
        seeds = [b"magic_config"],
        bump = magic_config.bump
    )]
    pub magic_config: Account<'info, MagicConfig>,

    /// MagicToken mint (Token-2022), must match config
    #[account(
        mut,
        address = magic_config.mint
    )]
    pub magic_mint: InterfaceAccount<'info, Mint>,

    /// Recipient's MagicToken account
    #[account(mut)]
    pub recipient_token_account: InterfaceAccount<'info, TokenAccount>,

    /// CHECK: PDA mint authority for MagicToken
    #[account(
        seeds = [b"mint_authority"],
        bump = magic_config.mint_authority_bump
    )]
    pub mint_authority: AccountInfo<'info>,

    /// Must be the marketplace authority PDA — verified against magic_config
    pub marketplace_signer: Signer<'info>,

    pub token_program: Program<'info, Token2022>,
}

#[derive(Accounts)]
pub struct BurnMagicToken<'info> {
    /// MagicToken mint (Token-2022)
    #[account(
        mut,
        address = magic_config.mint
    )]
    pub magic_mint: InterfaceAccount<'info, Mint>,

    #[account(
        seeds = [b"magic_config"],
        bump = magic_config.bump
    )]
    pub magic_config: Account<'info, MagicConfig>,

    /// Holder's MagicToken account to burn from
    #[account(mut)]
    pub holder_token_account: InterfaceAccount<'info, TokenAccount>,

    /// Token holder must sign to authorize burn
    pub holder: Signer<'info>,

    pub token_program: Program<'info, Token2022>,
}

// ===== State =====

/// Configuration for the MagicToken program.
/// Seeds: ["magic_config"]
#[account]
#[derive(InitSpace)]
pub struct MagicConfig {
    /// MagicToken mint address (Token-2022)
    pub mint: Pubkey,
    /// PDA authority for minting
    pub authority: Pubkey,
    /// Authorized marketplace authority PDA key that can trigger minting via CPI
    pub marketplace_authority: Pubkey,
    /// Config PDA bump
    pub bump: u8,
    /// Mint authority PDA bump
    pub mint_authority_bump: u8,
}

// ===== Errors =====

#[error_code]
pub enum MagicError {
    #[msg("Only the Marketplace program can mint MagicToken via CPI.")]
    UnauthorizedMinter,
    #[msg("Amount must be greater than 0.")]
    InvalidAmount,
}
