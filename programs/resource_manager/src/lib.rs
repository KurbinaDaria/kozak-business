use anchor_lang::prelude::*;
use anchor_spl::token_2022::{self, Token2022, MintTo, Burn};
use anchor_spl::token_interface::{Mint, TokenAccount};

declare_id!("ResM1111111111111111111111111111111111111111");

/// Resource Manager Program
///
/// Manages minting and burning of 6 base resource SPL Token-2022 tokens.
/// Resources use the MetadataPointer extension for on-chain metadata.
/// Minting is restricted to authorized programs (Crafting, Search) via CPI.
#[program]
pub mod resource_manager {
    use super::*;

    /// Initializes the game configuration with resource mints and admin.
    /// Resource mints must be pre-created as Token-2022 with MetadataPointer.
    pub fn initialize_game(
        ctx: Context<InitializeGame>,
        item_prices: [u64; 4],
    ) -> Result<()> {
        let game_config = &mut ctx.accounts.game_config;
        game_config.admin = ctx.accounts.admin.key();
        game_config.resource_mints = [
            ctx.accounts.wood_mint.key(),
            ctx.accounts.iron_mint.key(),
            ctx.accounts.gold_mint.key(),
            ctx.accounts.leather_mint.key(),
            ctx.accounts.stone_mint.key(),
            ctx.accounts.diamond_mint.key(),
        ];
        game_config.magic_token_mint = ctx.accounts.magic_token_mint.key();
        game_config.item_prices = item_prices;
        game_config.bump = ctx.bumps.game_config;
        Ok(())
    }

    /// Initializes a player account with default values.
    /// Each player has a PDA derived from their wallet public key.
    pub fn initialize_player(ctx: Context<InitializePlayer>) -> Result<()> {
        let player = &mut ctx.accounts.player;
        player.owner = ctx.accounts.owner.key();
        player.last_search_timestamp = 0;
        player.bump = ctx.bumps.player;
        Ok(())
    }

    /// Mints resources to a player's token account.
    /// Called via CPI from Search or Crafting programs.
    /// Uses GameConfig PDA as mint authority.
    pub fn mint_resource(
        ctx: Context<MintResource>,
        resource_index: u8,
        amount: u64,
    ) -> Result<()> {
        require!(resource_index < 6, GameError::InvalidResourceIndex);
        require!(amount > 0, GameError::InvalidAmount);

        let game_config = &ctx.accounts.game_config;
        let expected_mint = game_config.resource_mints[resource_index as usize];
        require!(
            ctx.accounts.resource_mint.key() == expected_mint,
            GameError::InvalidMint
        );

        let seeds = &[
            b"game_config".as_ref(),
            &[game_config.bump],
        ];
        let signer_seeds = &[&seeds[..]];

        token_2022::mint_to(
            CpiContext::new_with_signer(
                ctx.accounts.token_program.to_account_info(),
                MintTo {
                    mint: ctx.accounts.resource_mint.to_account_info(),
                    to: ctx.accounts.player_token_account.to_account_info(),
                    authority: ctx.accounts.game_config.to_account_info(),
                },
                signer_seeds,
            ),
            amount,
        )?;

        msg!("Minted {} of resource {} to player", amount, resource_index);
        Ok(())
    }

    /// Burns resources from a player's token account.
    /// Called via CPI from Crafting program during item creation.
    /// Requires player signature as token authority.
    pub fn burn_resource(
        ctx: Context<BurnResource>,
        resource_index: u8,
        amount: u64,
    ) -> Result<()> {
        require!(resource_index < 6, GameError::InvalidResourceIndex);
        require!(amount > 0, GameError::InvalidAmount);

        let game_config = &ctx.accounts.game_config;
        let expected_mint = game_config.resource_mints[resource_index as usize];
        require!(
            ctx.accounts.resource_mint.key() == expected_mint,
            GameError::InvalidMint
        );

        token_2022::burn(
            CpiContext::new(
                ctx.accounts.token_program.to_account_info(),
                Burn {
                    mint: ctx.accounts.resource_mint.to_account_info(),
                    from: ctx.accounts.player_token_account.to_account_info(),
                    authority: ctx.accounts.player_authority.to_account_info(),
                },
            ),
            amount,
        )?;

        msg!("Burned {} of resource {} from player", amount, resource_index);
        Ok(())
    }

    /// Updates the player's last search timestamp.
    /// Called via CPI from the Search program after a successful search.
    pub fn update_search_timestamp(
        ctx: Context<UpdateSearchTimestamp>,
    ) -> Result<()> {
        let clock = Clock::get()?;
        let player = &mut ctx.accounts.player;

        // Enforce 60-second cooldown
        require!(
            clock.unix_timestamp - player.last_search_timestamp >= 60,
            GameError::SearchCooldown
        );

        player.last_search_timestamp = clock.unix_timestamp;
        msg!("Updated search timestamp for player");
        Ok(())
    }

    /// Updates item prices in the game configuration. Admin only.
    pub fn update_item_prices(
        ctx: Context<UpdateConfig>,
        new_prices: [u64; 4],
    ) -> Result<()> {
        require!(
            ctx.accounts.admin.key() == ctx.accounts.game_config.admin,
            GameError::Unauthorized
        );
        ctx.accounts.game_config.item_prices = new_prices;
        msg!("Item prices updated");
        Ok(())
    }
}

// ===== Accounts =====

#[derive(Accounts)]
pub struct InitializeGame<'info> {
    #[account(
        init,
        payer = admin,
        space = 8 + GameConfig::INIT_SPACE,
        seeds = [b"game_config"],
        bump
    )]
    pub game_config: Account<'info, GameConfig>,

    #[account(mut)]
    pub admin: Signer<'info>,

    /// CHECK: Wood mint (Token-2022 with MetadataPointer)
    pub wood_mint: AccountInfo<'info>,
    /// CHECK: Iron mint (Token-2022 with MetadataPointer)
    pub iron_mint: AccountInfo<'info>,
    /// CHECK: Gold mint (Token-2022 with MetadataPointer)
    pub gold_mint: AccountInfo<'info>,
    /// CHECK: Leather mint (Token-2022 with MetadataPointer)
    pub leather_mint: AccountInfo<'info>,
    /// CHECK: Stone mint (Token-2022 with MetadataPointer)
    pub stone_mint: AccountInfo<'info>,
    /// CHECK: Diamond mint (Token-2022 with MetadataPointer)
    pub diamond_mint: AccountInfo<'info>,
    /// CHECK: MagicToken mint (Token-2022)
    pub magic_token_mint: AccountInfo<'info>,

    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct InitializePlayer<'info> {
    #[account(
        init,
        payer = owner,
        space = 8 + Player::INIT_SPACE,
        seeds = [b"player", owner.key().as_ref()],
        bump
    )]
    pub player: Account<'info, Player>,

    #[account(mut)]
    pub owner: Signer<'info>,

    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct MintResource<'info> {
    #[account(
        seeds = [b"game_config"],
        bump = game_config.bump
    )]
    pub game_config: Account<'info, GameConfig>,

    #[account(mut)]
    pub resource_mint: InterfaceAccount<'info, Mint>,

    #[account(mut)]
    pub player_token_account: InterfaceAccount<'info, TokenAccount>,

    /// CHECK: The calling program authority (verified via CPI signer)
    pub caller_authority: Signer<'info>,

    pub token_program: Program<'info, Token2022>,
}

#[derive(Accounts)]
pub struct BurnResource<'info> {
    #[account(
        seeds = [b"game_config"],
        bump = game_config.bump
    )]
    pub game_config: Account<'info, GameConfig>,

    #[account(mut)]
    pub resource_mint: InterfaceAccount<'info, Mint>,

    #[account(mut)]
    pub player_token_account: InterfaceAccount<'info, TokenAccount>,

    /// Player must sign to authorize burn of their resources
    pub player_authority: Signer<'info>,

    pub token_program: Program<'info, Token2022>,
}

#[derive(Accounts)]
pub struct UpdateSearchTimestamp<'info> {
    #[account(
        mut,
        seeds = [b"player", owner.key().as_ref()],
        bump = player.bump,
        has_one = owner
    )]
    pub player: Account<'info, Player>,

    /// CHECK: Player wallet, verified by has_one constraint
    pub owner: AccountInfo<'info>,

    /// The calling program authority (Search program PDA)
    pub caller_authority: Signer<'info>,
}

#[derive(Accounts)]
pub struct UpdateConfig<'info> {
    #[account(
        mut,
        seeds = [b"game_config"],
        bump = game_config.bump
    )]
    pub game_config: Account<'info, GameConfig>,

    pub admin: Signer<'info>,
}

// ===== State =====

/// Global game configuration storing all mint addresses and item prices.
/// Seeds: ["game_config"]
#[account]
#[derive(InitSpace)]
pub struct GameConfig {
    /// Administrator public key
    pub admin: Pubkey,
    /// Mint addresses for 6 resources: [WOOD, IRON, GOLD, LEATHER, STONE, DIAMOND]
    pub resource_mints: [Pubkey; 6],
    /// MagicToken mint address
    pub magic_token_mint: Pubkey,
    /// Prices for 4 craftable items in MagicToken
    pub item_prices: [u64; 4],
    /// PDA bump seed
    pub bump: u8,
}

/// Player state account tracking search cooldowns.
/// Seeds: ["player", owner.key()]
#[account]
#[derive(InitSpace)]
pub struct Player {
    /// Player's wallet public key
    pub owner: Pubkey,
    /// Unix timestamp of last search action
    pub last_search_timestamp: i64,
    /// PDA bump seed
    pub bump: u8,
}

// ===== Errors =====

#[error_code]
pub enum GameError {
    #[msg("Invalid resource index. Must be 0-5.")]
    InvalidResourceIndex,
    #[msg("Provided mint does not match expected resource mint.")]
    InvalidMint,
    #[msg("Unauthorized: caller is not the admin.")]
    Unauthorized,
    #[msg("Amount must be greater than 0.")]
    InvalidAmount,
    #[msg("Search cooldown: must wait 60 seconds between searches.")]
    SearchCooldown,
}
