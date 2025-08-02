export function main(username) {
    const uuid = Ordinary.insertUserModel({
        username,
        comments: [],
        conversations: [],
        messages: [],
        display_name: username,
        pronouns: "",
    });

    Ordinary.setTokenClaims(
        username,
        { user: uuid, role: 1 },
    );
}
