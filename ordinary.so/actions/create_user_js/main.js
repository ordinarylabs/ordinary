export function main(account) {
    const uuid = Ordinary.insertUserModel({
        username: account,
        comments: [],
        conversations: [],
        messages: [],
        display_name: account,
        pronouns: "",
    });

    Ordinary.setTokenClaims(
        account,
        { user: uuid, role: 1 },
    );
}
